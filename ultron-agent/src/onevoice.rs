//! Only the user's voice. A voice print (WeSpeaker, Apache 2.0) tells whether
//! it is the user who speaks. If somebody talks over them, VoxLock
//! (github.com/arbazsiddiqui/voxlock, Apache 2.0) takes the others out; alone
//! it would not do, since it keeps whoever speaks when the user does not. Both
//! need a few seconds of the user's voice, which stay in the data folder.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use sherpa_onnx::{
    OfflineSpeechDenoiser, OfflineSpeechDenoiserConfig, SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig, Wave,
};

const RATE: usize = 16_000;
const THREADS: i32 = 4;
/// 20 ms.
const FRAME: usize = RATE / 50;
/// So alike is the user. In tests with short commands the same voice reached
/// 0.63 and more, others 0.27 at most; a real voice varies more than those.
const MINE: f32 = 0.4;
/// So little alike is surely somebody else.
const OTHER: f32 = 0.25;
/// The last words, to notice that somebody else goes on.
const LATELY: usize = RATE * 3 / 2;
/// Speech needed to know a voice, in seconds.
const NEEDED: f32 = 4.0;

pub struct OneVoice {
    models: PathBuf,
    sample: PathBuf,
    extractor: OnceLock<Option<SpeakerEmbeddingExtractor>>,
    /// The user's voice print and the filter that knows it, once needed.
    mine: Mutex<Option<Arc<Mine>>>,
}

struct Mine {
    print: Vec<f32>,
    filter: Option<OfflineSpeechDenoiser>,
}

impl OneVoice {
    pub fn new(models: PathBuf, sample: PathBuf) -> Self {
        Self { models, sample, extractor: OnceLock::new(), mine: Mutex::default() }
    }

    pub fn is_installed(&self) -> bool {
        ["enroll.onnx", "chunk_int8.onnx", "print.onnx"].iter().all(|model| self.models.join(model).is_file())
    }

    pub fn is_on(&self) -> bool {
        self.is_installed() && self.sample.is_file()
    }

    /// What makes a voice different from others, as numbers of length one.
    fn print_of(&self, sound: &[f32]) -> Option<Vec<f32>> {
        let extractor = self.extractor.get_or_init(|| {
            SpeakerEmbeddingExtractor::create(&SpeakerEmbeddingExtractorConfig {
                model: Some(self.models.join("print.onnx").to_string_lossy().into_owned()),
                num_threads: THREADS,
                ..Default::default()
            })
        }).as_ref()?;
        let stream = extractor.create_stream()?;
        stream.accept_waveform(RATE as i32, sound);
        stream.input_finished();
        let print = extractor.is_ready(&stream).then(|| extractor.compute(&stream)).flatten()?;
        let length = print.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        Some(print.into_iter().map(|x| x / length).collect())
    }

    fn mine(&self) -> Option<Arc<Mine>> {
        let mut mine = self.mine.lock().unwrap();
        if mine.is_none() && self.is_on() {
            let print = self.print_of(&spoken(Wave::read(&self.sample.to_string_lossy())?.samples()))?;
            let path = |p: &Path| Some(p.to_string_lossy().into_owned());
            let mut config = OfflineSpeechDenoiserConfig::default();
            config.model.num_threads = THREADS;
            config.model.voxlock.enroll_model = path(&self.models.join("enroll.onnx"));
            config.model.voxlock.chunk_model = path(&self.models.join("chunk_int8.onnx"));
            config.model.voxlock.voice_sample = path(&self.sample);
            *mine = Some(Arc::new(Mine { print, filter: OfflineSpeechDenoiser::create(&config) }));
        }
        mine.clone()
    }

    /// Load everything ahead of the first sentence.
    pub fn warm(&self) {
        self.mine();
    }

    /// How much a voice is like the user's: 1 is the same, 0 not at all.
    /// Nothing if too little was said to tell.
    fn likeness(&self, sound: &[f32]) -> Option<f32> {
        let words = spoken(sound);
        if words.len() < RATE * 2 / 5 {
            return None;
        }
        Some(self.mine()?.print.iter().zip(&self.print_of(&words)?).map(|(a, b)| a * b).sum())
    }

    /// Whether the user speaks here.
    pub fn is_mine(&self, sound: &[f32]) -> bool {
        self.likeness(sound).is_some_and(|like| like >= MINE)
    }

    /// Whether by now somebody else speaks instead of the user.
    pub fn is_others_turn(&self, sound: &[f32]) -> bool {
        let Some(lately) = sound.len().checked_sub(LATELY).map(|from| &sound[from..]) else { return false };
        // The user may still be talking underneath.
        self.likeness(lately).is_some_and(|like| like < OTHER) && self.without_others(lately).is_none()
    }

    /// What the user said while others talked too, if they did say something.
    pub fn without_others(&self, sound: &[f32]) -> Option<Vec<f32>> {
        let kept = self.mine()?.filter.as_ref()?.run(sound, RATE as i32).samples;
        self.is_mine(&kept).then_some(kept)
    }

    /// Learn the user's voice from a recording.
    pub fn learn(&self, sound: &[f32]) -> Result<(), String> {
        if !self.is_installed() {
            return Err("The voice filter is not installed".into());
        }
        let loudest = frames(sound).fold(0.0, f32::max);
        let spoken = frames(sound).filter(|level| *level > (loudest / 8.0).max(0.008)).count() as f32 / 50.0;
        if spoken < NEEDED {
            return Err(format!("Only {spoken:.0} seconds of speech were heard. Read the whole text, close to the microphone."));
        }
        save(&self.sample, sound).map_err(|e| format!("Your voice could not be saved: {e}"))?;
        self.changed();
        self.warm();
        Ok(())
    }

    pub fn forget(&self) -> std::io::Result<()> {
        if self.sample.is_file() {
            std::fs::remove_file(&self.sample)?;
        }
        self.changed();
        Ok(())
    }

    fn changed(&self) {
        *self.mine.lock().unwrap() = None;
    }
}

fn frames(sound: &[f32]) -> impl Iterator<Item = f32> + '_ {
    sound.chunks(FRAME).map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt())
}

/// Without the silence.
fn spoken(sound: &[f32]) -> Vec<f32> {
    let loudest = frames(sound).fold(0.0, f32::max);
    sound.chunks(FRAME).zip(frames(sound)).filter(|(_, level)| *level > loudest / 20.0).flat_map(|(frame, _)| frame.to_vec()).collect()
}

/// A 16-bit WAV file.
fn save(file: &Path, sound: &[f32]) -> std::io::Result<()> {
    let (rate, size) = (RATE as u32, sound.len() as u32 * 2);
    let mut wav = Vec::with_capacity(44 + sound.len() * 2);
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.extend(sound.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()));
    std::fs::write(file, wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_the_silence_out() {
        let sound = [vec![0.0005f32; RATE], vec![0.1; RATE], vec![0.0005; RATE]].concat();
        assert_eq!(spoken(&sound).len(), RATE);
        assert!(spoken(&[]).is_empty());
    }

    /// How alike the voices in a folder are to the one in MY_VOICE.
    #[test]
    #[ignore]
    fn compares_voices() {
        let voice = OneVoice::new("models/voxlock".into(), std::env::var("MY_VOICE").unwrap().into());
        voice.warm();
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("EARS").unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        files.sort();
        for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "wav")) {
            let wave = Wave::read(&file.to_string_lossy()).unwrap();
            let sound = wave.samples();
            let begun = std::time::Instant::now();
            let raw = voice.likeness(sound);
            let took = begun.elapsed().as_millis();
            let begun = std::time::Instant::now();
            let kept = voice.mine().unwrap().filter.as_ref().unwrap().run(sound, RATE as i32).samples;
            println!("{:28} like {:.2} ({took} ms), without others {:.2} ({:.2}s for {:.1}s)", file.file_stem().unwrap().to_string_lossy(),
                raw.unwrap_or(-1.0), voice.likeness(&kept).unwrap_or(-1.0), begun.elapsed().as_secs_f32(), sound.len() as f32 / RATE as f32);
        }
    }

    #[test]
    fn does_nothing_until_a_voice_is_known() {
        let dir = std::env::temp_dir().join(format!("ultron-voice-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let voice = OneVoice::new(dir.clone(), dir.join("me.wav"));
        assert!(!voice.is_mine(&[0.1; RATE]) && voice.learn(&[0.1; RATE * 9]).is_err());
        for model in ["enroll.onnx", "chunk_int8.onnx", "print.onnx"] {
            std::fs::write(dir.join(model), "x").unwrap();
        }
        assert!(voice.learn(&[0.1; RATE * 2]).unwrap_err().contains("Only 2 seconds"));
        assert!(!voice.is_on());
        save(&dir.join("me.wav"), &[0.5; 100]).unwrap();
        assert_eq!(sherpa_onnx::Wave::read(&dir.join("me.wav").to_string_lossy()).unwrap().num_samples(), 100);
        assert!(voice.is_on());
        voice.forget().unwrap();
        assert!(!voice.is_on());
        let _ = std::fs::remove_dir_all(dir);
    }
}
