//! Speech to text (Moonshine base if it is there, else tiny) and text to speech (Supertonic), both run
//! on this computer through sherpa-onnx. Nothing is sent anywhere.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use sherpa_onnx::{
    GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig, Wave,
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
    media::MAX_UPLOAD,
};

const THREADS: i32 = 4;
/// Fewer steps are faster, more sound smoother.
const VOICE_STEPS: i32 = 2;
/// The recogniser is meant for short pieces.
const PIECE_SECONDS: usize = 20;
const MAX_SPOKEN: usize = 1_000;

pub struct Speech {
    dir: PathBuf,
    ears: OnceLock<Option<OfflineRecognizer>>,
    voice: OnceLock<Option<OfflineTts>>,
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
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, ears: OnceLock::new(), voice: OnceLock::new() }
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
        self.dir.join("tts/vocoder.int8.onnx").is_file()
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

    fn voice(&self) -> Option<&OfflineTts> {
        self.voice.get_or_init(|| {
            if !self.can_speak() {
                return None;
            }
            let mut config = OfflineTtsConfig::default();
            config.model.num_threads = THREADS;
            let model = &mut config.model.supertonic;
            model.duration_predictor = self.file("tts/duration_predictor.int8.onnx");
            model.text_encoder = self.file("tts/text_encoder.int8.onnx");
            model.vector_estimator = self.file("tts/vector_estimator.int8.onnx");
            model.vocoder = self.file("tts/vocoder.int8.onnx");
            model.tts_json = self.file("tts/tts.json");
            model.unicode_indexer = self.file("tts/unicode_indexer.bin");
            model.voice_style = self.file("tts/voice.bin");
            OfflineTts::create(&config)
        }).as_ref()
    }

    /// Load both models ahead of the first use, which would otherwise wait.
    pub fn warm(self: &Arc<Self>) {
        let speech = self.clone();
        std::thread::spawn(move || {
            speech.ears();
            speech.voice();
        });
    }

    /// The words in a WAV file.
    pub fn listen(&self, file: &Path) -> Result<String, &'static str> {
        let ears = self.ears().ok_or("speech to text is not installed")?;
        let wave = Wave::read(&file.to_string_lossy()).ok_or("only 16-bit WAV audio can be read")?;
        let rate = wave.sample_rate().max(1);
        let words: Vec<String> = pieces(wave.samples(), rate as usize)
            .into_iter()
            .filter(|piece| !piece.is_empty())
            .filter_map(|piece| {
                let stream = ears.create_stream();
                stream.accept_waveform(rate, piece);
                ears.decode(&stream);
                stream.get_result().map(|r| r.text.trim().to_string())
            })
            .filter(|text| !text.is_empty())
            .collect();
        Ok(words.join(" "))
    }

    /// `text` spoken, written to a WAV file.
    pub fn say(&self, text: &str, file: &Path) -> Result<(), &'static str> {
        let voice = self.voice().ok_or("text to speech is not installed")?;
        let settings = GenerationConfig { num_steps: VOICE_STEPS, ..Default::default() };
        let audio = voice
            .generate_with_config(text, &settings, None::<fn(&[f32], f32) -> bool>)
            .ok_or("that could not be spoken")?;
        audio.save(&file.to_string_lossy()).then_some(()).ok_or("could not write the audio")
    }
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
}
