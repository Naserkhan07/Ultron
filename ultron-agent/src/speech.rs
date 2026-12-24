//! Speech to text and text to speech (Supertonic), run on this computer
//! through sherpa-onnx. Nothing is sent anywhere.
//!
//! Two recognisers work together. Nemotron, if it is installed, listens while
//! the user speaks and knows Hindi. Moonshine (base if it is there, else tiny)
//! knows only English, but that better and at once, so it has the last word there.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, Path as Address, Query},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use sherpa_onnx::{
    GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig, OnlineRecognizer,
    OnlineRecognizerConfig, OnlineStream, Wave,
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
    hinglish,
    instant::{Heard as Mending, Intent, mend, read, read_all},
    media::MAX_UPLOAD,
    onevoice::OneVoice,
};

const THREADS: i32 = 4;
/// Fewer steps are faster, more sound smoother.
const VOICE_STEPS: i32 = 2;
/// Which of the ten voices in the model speaks: a man.
const SPEAKER: i32 = 5;
/// The newer voice: with fewer steps Hindi is hard to understand.
const BOTH_STEPS: i32 = 4;
/// More make the newer voice slower, and leave less for everything else.
const BOTH_THREADS: i32 = 2;
/// The recogniser is meant for short pieces.
const PIECE_SECONDS: usize = 20;
const MAX_SPOKEN: usize = 1_000;
/// Samples a second, as the interface records.
const RATE: usize = 16_000;
/// The longest sentence kept; the interface cuts well before.
const LONGEST: usize = 60 * RATE;
/// Seconds of speech that are still read while Ultron itself speaks.
const WHILE_TALKING: usize = 6;
/// A sentence nobody added to for this long was given up.
const FORGOTTEN: Duration = Duration::from_secs(60);

static OWN_NAME: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)\b[aou]lt?r[aou]n\b").unwrap());

/// "Hey Ultron" said quickly.
static CALLED: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)\b(?:hail|hell|hey\s*l|hel)[\s-]*tr[aou]n\b").unwrap());

/// A lone "hey" is so short that little of it is understood.
static HEY: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)^(?:h|hay|heh|he|hey)[\s.,!?]*$").unwrap());

static STOP: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)\b(stop|enough|okay|quiet|awake|bas|band|ruko|chup)\b").unwrap());

/// A sentence that is being spoken.
#[derive(Default)]
struct Sentence {
    /// The user was heard in it.
    mine: bool,
    /// By now somebody else talks; nothing more is added.
    over: bool,
    stream: Option<OnlineStream>,
    /// How many of the samples the stream has heard.
    streamed: usize,
    samples: Vec<f32>,
    /// What the English recogniser made of the first so many samples.
    english: (usize, String),
}

/// How a sentence goes on.
#[derive(Clone, Copy, PartialEq)]
enum Now {
    Going,
    /// Quiet for a moment.
    Pause,
    End,
}

/// What a sentence says so far.
#[derive(Default)]
struct Said {
    text: String,
    /// If the user's voice is known: whether it was heard, and whether by now
    /// somebody else goes on talking.
    mine: Option<(bool, bool)>,
    /// It is a whole command that can be carried out as it is.
    whole: bool,
}

pub struct Speech {
    pub one_voice: OneVoice,
    dir: PathBuf,
    ears: OnceLock<Option<OfflineRecognizer>>,
    live: OnceLock<Option<OnlineRecognizer>>,
    voice: OnceLock<Option<OfflineTts>>,
    hindi: OnceLock<Option<OfflineTts>>,
    sentences: Mutex<HashMap<String, (Instant, Arc<Mutex<Sentence>>)>>,
}

/// The part with the voice, and `before` and `after` seconds around it. The
/// recogniser finds nothing in a short word with much quiet around it, and the
/// voice model begins with up to a second of nothing.
fn trimmed(samples: &[f32], rate: usize, before: f32, after: f32) -> &[f32] {
    let step = (rate / 50).max(1);
    let loud: Vec<f32> = samples.chunks(step).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let (Some(quiet), Some(loudest)) = (sorted.get(sorted.len() / 10), sorted.last()) else { return samples };
    // In a loud room the quiet is not silent.
    let voice = (quiet * 2.5).max(loudest * 0.05).min(loudest * 0.25);
    let (Some(first), Some(last)) = (loud.iter().position(|l| *l > voice), loud.iter().rposition(|l| *l > voice)) else { return samples };
    let seconds = |s: f32| (s * rate as f32) as usize;
    &samples[(first * step).saturating_sub(seconds(before))..((last + 1) * step + seconds(after)).min(samples.len())]
}

/// Samples as a 16-bit WAV file.
fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + size).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&[1, 0, 1, 0]);
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(&[2, 0, 16, 0]);
    file.extend_from_slice(b"data");
    file.extend_from_slice(&size.to_le_bytes());
    file.extend(samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    file
}

/// Where to cut long speech: the quietest moment near the end of each piece.
fn pieces(samples: &[f32], rate: usize) -> Vec<&[f32]> {
    let (longest, window) = ((PIECE_SECONDS * rate).max(1), (rate / 5).max(1));
    let mut rest = samples;
    let mut found = Vec::new();
    while rest.len() > longest {
        let loudness = |start: &usize| rest[*start..start + window].iter().map(|s| s * s).sum::<f32>();
        let cut = (longest * 3 / 4..longest - window)
            .step_by(window)
            .min_by(|a, b| loudness(a).total_cmp(&loudness(b)))
            .map_or(longest, |start| start + window / 2);
        found.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    found.push(rest);
    found
}

impl Speech {
    /// `voice` is where a recording of the user's voice is kept.
    pub fn new(dir: PathBuf, voice: PathBuf) -> Self {
        Self { one_voice: OneVoice::new(dir.join("voxlock"), voice), dir, ears: OnceLock::new(), live: OnceLock::new(), voice: OnceLock::new(), hindi: OnceLock::new(), sentences: Mutex::default() }
    }

    fn file(&self, name: &str) -> Option<String> {
        Some(self.dir.join(name).to_string_lossy().into_owned())
    }

    /// The bigger recogniser understands accents and noisy rooms much better.
    /// It is over GitHub's size limit, so a copy from there has only the small one.
    fn ears_dir(&self) -> &'static str {
        if self.dir.join("stt-base/decoder_model_merged.ort").is_file() { "stt-base" } else { "stt" }
    }

    pub fn can_listen(&self) -> bool {
        self.dir.join(self.ears_dir()).join("encoder_model.ort").is_file()
    }

    pub fn can_speak(&self) -> bool {
        self.dir.join(self.voice_dir()).join("vocoder.int8.onnx").is_file()
    }

    fn ears(&self) -> Option<&OfflineRecognizer> {
        self.ears.get_or_init(|| {
            if !self.can_listen() {
                return None;
            }
            let mut config = OfflineRecognizerConfig::default();
            config.model_config.num_threads = THREADS;
            config.model_config.moonshine.encoder = self.file(&format!("{}/encoder_model.ort", self.ears_dir()));
            config.model_config.moonshine.merged_decoder = self.file(&format!("{}/decoder_model_merged.ort", self.ears_dir()));
            config.model_config.tokens = self.file(&format!("{}/tokens.txt", self.ears_dir()));
            OfflineRecognizer::create(&config)
        }).as_ref()
    }

    /// Hears Hindi and English while they are spoken. Too big for GitHub, so
    /// it is there only if the user installed it.
    fn live(&self) -> Option<&OnlineRecognizer> {
        self.live.get_or_init(|| {
            if !self.dir.join("stt-live/encoder.int8.onnx").is_file() {
                return None;
            }
            let mut config = OnlineRecognizerConfig::default();
            config.model_config.num_threads = THREADS;
            config.model_config.transducer.encoder = self.file("stt-live/encoder.int8.onnx");
            config.model_config.transducer.decoder = self.file("stt-live/decoder.int8.onnx");
            config.model_config.transducer.joiner = self.file("stt-live/joiner.int8.onnx");
            config.model_config.tokens = self.file("stt-live/tokens.txt");
            OnlineRecognizer::create(&config)
        }).as_ref()
    }

    /// One voice for Hindi and English. Too big for GitHub, so a copy from
    /// there has the older one, which needs another voice for Hindi.
    fn speaks_both(&self) -> bool {
        self.dir.join("tts-3/vector_estimator.int8.onnx").is_file()
    }

    fn voice_dir(&self) -> &'static str {
        if self.speaks_both() { "tts-3" } else { "tts" }
    }

    fn voice(&self) -> Option<&OfflineTts> {
        self.voice.get_or_init(|| {
            if !self.can_speak() {
                return None;
            }
            let mut config = OfflineTtsConfig::default();
            config.model.num_threads = if self.speaks_both() { BOTH_THREADS } else { THREADS };
            let dir = self.voice_dir();
            let part = |name: &str| self.file(&format!("{dir}/{name}"));
            let model = &mut config.model.supertonic;
            model.duration_predictor = part("duration_predictor.int8.onnx");
            model.text_encoder = part("text_encoder.int8.onnx");
            model.vector_estimator = part("vector_estimator.int8.onnx");
            model.vocoder = part("vocoder.int8.onnx");
            model.tts_json = part("tts.json");
            model.unicode_indexer = part("unicode_indexer.bin");
            model.voice_style = part("voice.bin");
            OfflineTts::create(&config)
        }).as_ref()
    }

    /// Speaks Hindi, which the other voice cannot. It is there only if the user
    /// installed it.
    fn hindi(&self) -> Option<&OfflineTts> {
        self.hindi.get_or_init(|| {
            if self.speaks_both() || !self.dir.join("tts-hi/hi_IN-rohan-medium.onnx").is_file() {
                return None;
            }
            let mut config = OfflineTtsConfig::default();
            config.model.num_threads = THREADS;
            config.model.vits.model = self.file("tts-hi/hi_IN-rohan-medium.onnx");
            config.model.vits.tokens = self.file("tts-hi/tokens.txt");
            OfflineTts::create(&config)
        }).as_ref()
    }

    /// Load both models ahead of the first use, which would otherwise wait.
    pub fn warm(self: &Arc<Self>) {
        let speech = self.clone();
        std::thread::spawn(move || {
            speech.ears();
            speech.live();
            speech.one_voice.warm();
            speech.voice();
            speech.hindi();
        });
    }

    /// The words in a WAV file.
    pub fn listen(&self, file: &Path) -> Result<String, &'static str> {
        let wave = Wave::read(&file.to_string_lossy()).ok_or("only 16-bit WAV audio can be read")?;
        self.english(wave.samples(), wave.sample_rate().max(1))
    }

    fn english(&self, samples: &[f32], rate: i32) -> Result<String, &'static str> {
        let ears = self.ears().ok_or("speech to text is not installed")?;
        let words: Vec<String> = pieces(samples, rate as usize)
            .into_iter()
            .map(|piece| trimmed(piece, rate as usize, 0.1, 0.1))
            .filter(|piece| !piece.is_empty())
            .filter_map(|piece| {
                let stream = ears.create_stream();
                stream.accept_waveform(rate, piece);
                ears.decode(&stream);
                stream.get_result().map(|r| r.text.trim().to_string())
            })
            .filter(|text| !text.is_empty())
            .collect();
        let words = words.join(" ");
        if HEY.is_match(&words) {
            return Ok("Hey.".into());
        }
        Ok(OWN_NAME.replace_all(&CALLED.replace_all(&words, "Hey Ultron"), "Ultron").into_owned())
    }

    /// The next bit of a sentence that is being spoken, and what it says so
    /// far. At its end the last word is spoken for good and it is forgotten.
    fn hear(&self, id: &str, sound: &[f32], now: Now, talking: bool, check: &dyn Fn(&str) -> Mending) -> Result<Said, &'static str> {
        let end = now == Now::End;
        let sentence = {
            let mut all = self.sentences.lock().unwrap();
            all.retain(|_, (touched, _)| touched.elapsed() < FORGOTTEN);
            if end {
                all.remove(id).map(|(_, s)| s).unwrap_or_default()
            } else {
                let kept = all.entry(id.to_string()).or_insert_with(|| (Instant::now(), Arc::default()));
                kept.0 = Instant::now();
                kept.1.clone()
            }
        };
        let mut sentence = sentence.lock().unwrap();
        let sentence = &mut *sentence;
        if sentence.samples.len() + sound.len() > LONGEST {
            return Err("that sentence is too long");
        }
        if !self.one_voice.is_on() {
            sentence.samples.extend_from_slice(sound);
            return self.words(sentence, now, talking, check).map(|(text, whole)| Said { text, mine: None, whole });
        }
        if !sentence.over {
            sentence.samples.extend_from_slice(sound);
            if sentence.mine {
                if !end && self.one_voice.is_others_turn(&sentence.samples) {
                    sentence.over = true;
                    // Most of what was heard lately is already theirs.
                    sentence.samples.truncate(sentence.samples.len() - RATE);
                }
            } else if self.one_voice.is_mine(&sentence.samples) {
                sentence.mine = true;
            }
        }
        // Somebody talked over the user, or it is not the user at all.
        if end && !self.one_voice.is_mine(&sentence.samples) && let Some(kept) = self.one_voice.without_others(&sentence.samples) {
            *sentence = Sentence { mine: true, over: sentence.over, samples: kept, ..Sentence::default() };
        }
        let mine = Some((sentence.mine, sentence.over));
        if !sentence.mine {
            return Ok(Said { mine, ..Said::default() });
        }
        self.words(sentence, now, talking, check).map(|(text, whole)| Said { text, mine, whole })
    }

    /// The words of a sentence, and whether they are a whole command. While
    /// Ultron is `talking` it is read only when it has ended and is short:
    /// reading takes as much of the processor as speaking, which would falter.
    fn words(&self, sentence: &mut Sentence, now: Now, talking: bool, check: &dyn Fn(&str) -> Mending) -> Result<(String, bool), &'static str> {
        let end = now == Now::End;
        if talking && (now == Now::Going || sentence.samples.len() > RATE * WHILE_TALKING) {
            return Ok((String::new(), false));
        }
        // Something to open that nobody knows may be half a name.
        let whole = |text: &str| check(text) == Mending::Fine && read_all(text).is_some();
        let mut hindi = None;
        // To finish a stream twice throws inside the library and ends Ultron.
        let mut finished = false;
        if let Some(live) = self.live() {
            let stream = sentence.stream.get_or_insert_with(|| {
                let stream = live.create_stream();
                // With "auto" it takes some Hindi for other languages.
                stream.set_option("language", "hi-IN");
                stream
            });
            let read = || {
                while live.is_ready(stream) {
                    live.decode(stream);
                }
                stream_text(live, stream)
            };
            // All it has not heard yet.
            let news = &sentence.samples[sentence.streamed.min(sentence.samples.len())..];
            if !news.is_empty() {
                stream.accept_waveform(RATE as i32, news);
            }
            sentence.streamed = sentence.samples.len();
            let mut text = read();
            // The last words come out only when more sound follows them.
            if end && hinglish::leaning(&text) >= 0 {
                stream.accept_waveform(RATE as i32, &[0.0; RATE * 6 / 10]);
                stream.input_finished();
                finished = true;
                text = read();
            }
            hindi = (hinglish::leaning(&text) > 0).then(|| hinglish::roman(&text));
        }
        if let Some(text) = hindi {
            let whole = whole(&text);
            return Ok((text, whole));
        }
        // Less than a second gives wild guesses, and once a second is enough.
        // All of it is read each time, so a long one is read less often.
        let (read_to, ref known) = sentence.english;
        if now == Now::Going && sentence.samples.len() < read_to + (RATE * 9 / 10).max(sentence.samples.len() / 4) {
            return Ok((known.clone(), false));
        }
        sentence.english = (sentence.samples.len(), self.english(&sentence.samples, RATE as i32)?);
        let text = sentence.english.1.clone();
        if !end {
            let text = match check(&text) {
                Mending::Mended(meant) if now == Now::Pause => meant,
                _ => text,
            };
            let whole = now == Now::Pause && whole(&text);
            return Ok((text, whole));
        }
        let text = match check(&text) {
            Mending::Fine => text,
            Mending::Mended(meant) => meant,
            Mending::Unsure => {
                // The other recogniser heard it too, in its own way.
                let second = self.live().zip(sentence.stream.as_ref()).map(|(live, stream)| {
                    if !finished {
                        stream.accept_waveform(RATE as i32, &[0.0; RATE * 6 / 10]);
                        stream.input_finished();
                    }
                    while live.is_ready(stream) {
                        live.decode(stream);
                    }
                    hinglish::roman(&stream_text(live, stream))
                });
                match second.map(|second| (check(&second), second)) {
                    Some((Mending::Mended(meant), _)) => meant,
                    Some((Mending::Fine, second)) if matches!(read(&second), Some(Intent::Open(_) | Intent::Window { .. })) => second,
                    _ => text,
                }
            }
        };
        let whole = whole(&text);
        Ok((text, whole))
    }

    /// `text` spoken, written to a WAV file.
    pub fn say(&self, text: &str, file: &Path) -> Result<(), &'static str> {
        if hinglish::is_hindi(text) && let Some(voice) = self.hindi() {
            let sounds = crate::hindi::sounds(text);
            if !sounds.is_empty() {
                let settings = GenerationConfig { phoneme_codepoints: Some(sounds), ..Default::default() };
                let audio = voice.generate_with_config("", &settings, None::<fn(&[f32], f32) -> bool>).ok_or("that could not be spoken")?;
                return save(&audio, file);
            }
        }
        let voice = self.voice().ok_or("text to speech is not installed")?;
        let both = self.speaks_both();
        let hindi = both && hinglish::is_hindi(text);
        let text = if hindi { crate::hindi::written(text) } else { text.to_string() };
        let extra = both.then(|| std::collections::HashMap::from([("lang".to_string(), json!(if hindi { "hi" } else { "en" }))]));
        let steps = if both { BOTH_STEPS } else { VOICE_STEPS };
        let settings = GenerationConfig { num_steps: steps, sid: SPEAKER, extra, ..Default::default() };
        let audio = voice
            .generate_with_config(&text, &settings, None::<fn(&[f32], f32) -> bool>)
            .ok_or("that could not be spoken")?;
        save(&audio, file)
    }
}

/// Without the silence around it, so that sentences follow each other closely.
fn save(audio: &sherpa_onnx::GeneratedAudio, file: &Path) -> Result<(), &'static str> {
    let rate = audio.sample_rate().max(1) as u32;
    std::fs::write(file, wav(trimmed(audio.samples(), rate as usize, 0.04, 0.16), rate)).map_err(|_| "could not write the audio")
}

fn stream_text(live: &OnlineRecognizer, stream: &OnlineStream) -> String {
    live.get_result(stream).map(|r| r.text.trim().to_string()).unwrap_or_default()
}

#[derive(serde::Deserialize)]
struct Heard {
    #[serde(default)]
    end: bool,
    /// The user has paused: read all of it now, to see if it is a whole command.
    #[serde(default)]
    pause: bool,
    /// Ultron is speaking meanwhile.
    #[serde(default)]
    talking: bool,
}

/// A sentence in bits, while it is spoken: 16-bit samples, 16,000 a second.
async fn hear(state: AppState, Address(id): Address<String>, Query(heard): Query<Heard>, sound: Bytes) -> Response {
    let samples = samples(&sound);
    let app = state.0.clone();
    let now = if heard.end { Now::End } else if heard.pause { Now::Pause } else { Now::Going };
    let own_voice = app.notices.speaking();
    let text = tokio::task::spawn_blocking(move || {
        let opener = &app.pilot.opener;
        app.speech.hear(&id, &samples, now, heard.talking || own_voice, &|text| mend(text, &|name| opener.knows(name), &|name| opener.sounds_like(name)))
    })
    .await;
    let text = text.unwrap_or(Err("the recording could not be read")).map(|mut said| {
        // Ultron is saying a reminder: only "stop" counts then.
        if own_voice && !STOP.is_match(&said.text) {
            said = Said { mine: said.mine, ..Said::default() };
        }
        // The name of a routine is a whole command too.
        said.whole |= now != Now::Going && state.0.routines.asked(&said.text).is_some();
        said
    });
    match text {
        Ok(Said { text, mine: None, whole }) => Json(json!({"text": text, "whole": whole})).into_response(),
        Ok(Said { text, mine: Some((mine, over)), whole }) => Json(json!({"text": text, "whole": whole, "mine": mine, "over": over})).into_response(),
        Err(why) => fail(StatusCode::BAD_REQUEST, why),
    }
}

fn my_voice(app: &App) -> Response {
    let voice = &app.speech.one_voice;
    Json(json!({"installed": voice.is_installed(), "learned": voice.is_on()})).into_response()
}

async fn known_voice(state: AppState) -> Response {
    my_voice(&state.0)
}

/// Learn the user's voice from a recording, as `hear` takes it.
async fn learn_voice(state: AppState, sound: Bytes) -> Response {
    let app = state.0.clone();
    match tokio::task::spawn_blocking(move || app.speech.one_voice.learn(&samples(&sound))).await {
        Ok(Ok(())) => my_voice(&state.0),
        Ok(Err(why)) => fail(StatusCode::BAD_REQUEST, &why),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "The recording could not be read"),
    }
}

async fn forget_voice(state: AppState) -> Response {
    match state.0.speech.one_voice.forget() {
        Ok(()) => my_voice(&state.0),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "The recording of your voice could not be deleted"),
    }
}

fn samples(sound: &[u8]) -> Vec<f32> {
    sound.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect()
}

fn temporary() -> PathBuf {
    std::env::temp_dir().join(format!("ultron-{}.wav", uuid::Uuid::new_v4().simple()))
}

async fn transcribe(state: AppState, mut form: Multipart) -> Response {
    while let Ok(Some(field)) = form.next_field().await {
        if field.name() != Some("file") {
            continue;
        }
        let Ok(data) = field.bytes().await else {
            return fail(StatusCode::PAYLOAD_TOO_LARGE, "The recording is too large");
        };
        let speech = state.0.speech.clone();
        let heard = tokio::task::spawn_blocking(move || {
            let file = temporary();
            std::fs::write(&file, &data).map_err(|_| "could not save the recording")?;
            let text = speech.listen(&file);
            let _ = std::fs::remove_file(&file);
            text
        });
        return match heard.await.unwrap_or(Err("the recording could not be read")) {
            Ok(text) => Json(json!({"text": text})).into_response(),
            Err(why) => fail(StatusCode::BAD_REQUEST, why),
        };
    }
    fail(StatusCode::BAD_REQUEST, "No recording was sent")
}

async fn speak(state: AppState, Json(body): Json<Value>) -> Response {
    let text: String = body["text"].as_str().unwrap_or_default().trim().chars().take(MAX_SPOKEN).collect();
    if text.is_empty() {
        return fail(StatusCode::BAD_REQUEST, "There is no text");
    }
    let speech = state.0.speech.clone();
    let spoken = tokio::task::spawn_blocking(move || {
        let file = temporary();
        let done = speech.say(&text, &file).and_then(|()| std::fs::read(&file).map_err(|_| "could not read the audio"));
        let _ = std::fs::remove_file(&file);
        done
    });
    match spoken.await.unwrap_or(Err("that could not be spoken")) {
        Ok(audio) => ([(header::CONTENT_TYPE, "audio/wav")], audio).into_response(),
        Err(why) => fail(StatusCode::SERVICE_UNAVAILABLE, why),
    }
}

async fn kind(state: AppState) -> Json<Value> {
    let kind = if state.0.speech.can_listen() { "local_whisper" } else { "disabled" };
    Json(json!({"transcription_provider_type": kind}))
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/workspace/transcription-provider-type", get(kind))
        .route("/workspace/transcribe", post(transcribe).layer(DefaultBodyLimit::max(MAX_UPLOAD)))
        .route("/workspace/hear/{id}", post(hear).layer(DefaultBodyLimit::max(LONGEST * 2)))
        .route("/workspace/my-voice", get(known_voice).post(learn_voice).delete(forget_voice).layer(DefaultBodyLimit::max(LONGEST * 2)))
        .route("/tts", post(speak))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_long_speech_at_a_quiet_moment() {
        let mut samples = vec![0.5f32; 45 * 100];
        samples[17 * 100..18 * 100].fill(0.0);
        let found = pieces(&samples, 100);
        assert_eq!(found.iter().map(|p| p.len()).sum::<usize>(), samples.len());
        assert!(found.iter().all(|p| p.len() <= 2_000));
        assert!((1_700..1_800).contains(&found[0].len()), "{}", found[0].len());
    }

    #[test]
    fn keeps_the_voice_and_little_of_the_quiet() {
        // Half a second of voice in three seconds of faint noise.
        let noise = |i: usize| if i % 2 == 0 { 0.002 } else { -0.002 };
        let sound: Vec<f32> = (0..300).map(|i| if (100..150).contains(&i) { 0.3 } else { noise(i) }).collect();
        let kept = trimmed(&sound, 100, 0.1, 0.2);
        assert_eq!(kept.len(), 10 + 50 + 20);
        assert_eq!(kept[10], 0.3);
        assert_eq!(trimmed(&[], 100, 0.1, 0.1).len(), 0);
        assert_eq!(trimmed(&[0.0; 50], 100, 0.1, 0.1).len(), 50);
        assert_eq!(wav(&kept[..4], 44_100).len(), 44 + 8);
        assert_eq!(OWN_NAME.replace_all(&CALLED.replace_all("Hail trun, open it", "Hey Ultron"), "Ultron"), "Hey Ultron, open it");
    }

    /// How high each voice of the model speaks, to tell the men from the women.
    #[test]
    #[ignore]
    fn measures_the_voices() {
        let speech = Speech::new("models".into(), PathBuf::new());
        let voice = speech.voice().unwrap();
        for sid in 0..voice.num_speakers() {
            let settings = GenerationConfig { num_steps: VOICE_STEPS, sid, ..Default::default() };
            let audio = voice.generate_with_config("Hello, I am Ultron. I opened the calculator for you.", &settings, None::<fn(&[f32], f32) -> bool>).unwrap();
            let rate = audio.sample_rate() as usize;
            let mut tones: Vec<usize> = audio.samples().chunks_exact(rate / 20).filter(|c| c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32 > 0.002).map(|c| {
                let like = |lag: usize| c.iter().zip(&c[lag..]).map(|(a, b)| a * b).sum::<f32>() / (c.len() - lag) as f32;
                rate / (rate / 350..rate / 65).max_by(|a, b| like(*a).total_cmp(&like(*b))).unwrap()
            }).collect();
            tones.sort();
            println!("voice {sid}: about {} Hz", tones[tones.len() / 2]);
        }
    }

    /// How long the voice takes for short and long sentences:
    /// `cargo test times_the_voice -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn times_the_voice() {
        let speech = Speech::new("models".into(), PathBuf::new());
        let file = std::env::temp_dir().join(format!("ultron-time-{}.wav", std::process::id()));
        speech.say("Hello.", &file).unwrap();
        let mut told = Vec::new();
        for text in ["Opened Chrome.", "Maine Chrome khol diya hai.", "The battery is at 96 percent and plugged in, so you can work for a long time.", "कल सुबह नौ बजे मैं आपको मीटिंग के बारे में याद दिला दूँगा।"] {
            let begun = Instant::now();
            speech.say(text, &file).unwrap();
            let took = begun.elapsed().as_secs_f32();
            let wave = Wave::read(&file.to_string_lossy()).unwrap();
            told.push(format!("{took:.2}/{:.1}", wave.samples().len() as f32 / wave.sample_rate() as f32));
        }
        println!("seconds needed/spoken: {}", told.join("  "));
    }

    /// The Hindi voice speaks, and the recogniser says what it understood:
    /// `cargo test speaks_hindi -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speaks_hindi() {
        let speech = Speech::new("models".into(), PathBuf::new());
        let live = speech.live().unwrap();
        for text in ["नमस्ते, मैं अल्ट्रॉन हूँ। आज मौसम बहुत अच्छा है।", "कल सुबह नौ बजे मैं आपको मीटिंग के बारे में याद दिला दूँगा।", "Maine Chrome khol diya hai.",
            "आपके लैपटॉप की बैटरी 45 प्रतिशत है और चार्ज नहीं हो रही है।", "दरवाज़ा बंद करो और गाना चलाओ।", "ठीक है, फ़ाइल भेज दी गई है।", "Aapki do meeting hain, pehli 11 baje.", "Maine Notepad band kar diya hai.", "I opened the calculator for you. The battery is at 96 percent."] {
            let file = std::env::temp_dir().join(format!("ultron-hindi-{}.wav", std::process::id()));
            let begun = Instant::now();
            speech.say(text, &file).unwrap();
            let took = begun.elapsed().as_secs_f32();
            let wave = Wave::read(&file.to_string_lossy()).unwrap();
            let stream = live.create_stream();
            stream.set_option("language", "hi-IN");
            stream.accept_waveform(wave.sample_rate(), &[vec![0.0; 8_000], wave.samples().to_vec(), vec![0.0; 16_000]].concat());
            stream.input_finished();
            while live.is_ready(&stream) {
                live.decode(&stream);
            }
            if !hinglish::is_hindi(text) {
                println!("  english: {}", speech.english(wave.samples(), wave.sample_rate()).unwrap());
            }
            println!("{text}\n  heard: {}  ({took:.2}s for {:.1}s)", stream_text(live, &stream), wave.samples().len() as f32 / wave.sample_rate() as f32);
        }
    }

    /// What is heard in a folder of 16 kHz recordings, sent as the interface
    /// does it: `EARS=folder cargo test hears_a_folder -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn hears_a_folder() {
        let speech = Speech::new("models".into(), std::env::var("MY_VOICE").unwrap_or_default().into());
        let _ = (speech.ears().is_some(), speech.live().is_some(), speech.one_voice.warm());
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("EARS").unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        files.retain(|f| f.extension().is_some_and(|e| e == "wav"));
        files.sort();
        for file in files {
            let wave = Wave::read(&file.to_string_lossy()).unwrap();
            assert_eq!(wave.sample_rate(), RATE as i32);
            // The interface sends the silence before and after as well.
            let sound = [vec![0.0; RATE * 4 / 10], wave.samples().to_vec(), vec![0.0; RATE * 7 / 10]].concat();
            let (mut behind, mut live) = (0.0f32, Vec::new());
            for bit in sound.chunks(RATE / 3) {
                let begun = Instant::now();
                live.push(speech.hear("a", bit, Now::Going, false, &|_| Mending::Fine).unwrap().text);
                behind = (behind + begun.elapsed().as_secs_f32() - bit.len() as f32 / RATE as f32).max(0.0);
            }
            let begun = Instant::now();
            let said = speech.hear("a", &[], Now::End, false, &|_| Mending::Fine).unwrap();
            let text = format!("{} {:?}", said.text, said.mine);
            live.dedup();
            println!("{}: {text}\n    after the pause {:.2}s; live: {}", file.file_stem().unwrap().to_string_lossy(), behind + begun.elapsed().as_secs_f32(), live.join(" > "));
        }
    }
}
