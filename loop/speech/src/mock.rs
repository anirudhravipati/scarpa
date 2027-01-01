//! Deterministic mock providers for tests, eval and playback/barge-in flow proofs.
//!
//! [`MockAsr`] returns scripted transcripts and records how many samples it received;
//! [`MockTts`] returns a deterministic valid sine (or silent) PCM16 buffer whose length
//! depends only on the text length.

use std::sync::Mutex;

use crate::{
    validate_asr_input, AsrProvider, AudioPcm, SpeechError, Transcript, TtsProvider,
    MAX_REPLY_SAMPLES_16K, TARGET_SAMPLE_RATE,
};

/// Deterministic scripted ASR.
///
/// - `MockAsr::new()` returns `"mock transcript (<duration> ms)"` (language `en`) for every
///   call.
/// - `MockAsr::scripted(...)` returns the scripted entries in call order and repeats the
///   last entry once the script is exhausted. `duration_ms` is always computed from the
///   audio actually passed in (samples / 16), never taken from the script.
#[derive(Debug)]
pub struct MockAsr {
    script: Vec<(String, Option<String>)>,
    call_samples: Mutex<Vec<usize>>,
}

impl Default for MockAsr {
    fn default() -> Self {
        Self::new()
    }
}

impl MockAsr {
    pub fn new() -> Self {
        MockAsr {
            script: Vec::new(),
            call_samples: Mutex::new(Vec::new()),
        }
    }

    /// Scripted transcripts: `(text, language)` pairs returned in call order.
    pub fn scripted<I, S>(entries: I) -> Self
    where
        I: IntoIterator<Item = (S, Option<S>)>,
        S: Into<String>,
    {
        MockAsr {
            script: entries
                .into_iter()
                .map(|(t, l)| (t.into(), l.map(Into::into)))
                .collect(),
            call_samples: Mutex::new(Vec::new()),
        }
    }

    /// Scripted texts with language `en`.
    pub fn scripted_texts<I, S>(texts: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        MockAsr {
            script: texts
                .into_iter()
                .map(|t| (t.into(), Some("en".to_string())))
                .collect(),
            call_samples: Mutex::new(Vec::new()),
        }
    }

    /// Number of `transcribe` calls so far.
    pub fn call_count(&self) -> usize {
        self.call_samples.lock().map(|v| v.len()).unwrap_or(0)
    }

    /// Sample counts of every `transcribe` call, in order.
    pub fn call_samples(&self) -> Vec<usize> {
        self.call_samples
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default()
    }
}

impl AsrProvider for MockAsr {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        validate_asr_input(pcm16_16k)?;
        let duration_ms = (pcm16_16k.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;
        let call_index = {
            let mut calls = self
                .call_samples
                .lock()
                .map_err(|_| SpeechError::Recognition("mock ASR lock poisoned".to_string()))?;
            let idx = calls.len();
            calls.push(pcm16_16k.len());
            idx
        };
        let (text, language) = if self.script.is_empty() {
            (
                format!("mock transcript ({duration_ms} ms)"),
                Some("en".to_string()),
            )
        } else {
            let idx = call_index.min(self.script.len() - 1);
            self.script[idx].clone()
        };
        Ok(Transcript {
            text,
            language,
            duration_ms,
        })
    }
}

/// Deterministic TTS: a sine tone (or silence when amplitude is 0).
///
/// Defaults: 16 kHz mono, 440 Hz, amplitude 0.25 of full scale, 20 ms per Unicode scalar
/// (at least one scalar), capped at [`MAX_REPLY_SAMPLES_16K`] samples (2 MiB of PCM16).
#[derive(Debug, Clone)]
pub struct MockTts {
    sample_rate: u32,
    frequency_hz: f32,
    amplitude: f32,
    ms_per_char: u32,
    max_samples: usize,
}

impl Default for MockTts {
    fn default() -> Self {
        Self::new()
    }
}

impl MockTts {
    pub fn new() -> Self {
        MockTts {
            sample_rate: TARGET_SAMPLE_RATE,
            frequency_hz: 440.0,
            amplitude: 0.25,
            ms_per_char: 20,
            max_samples: MAX_REPLY_SAMPLES_16K,
        }
    }

    /// A silent provider (all-zero PCM) with the same timing rules.
    pub fn silent() -> Self {
        Self::new().with_amplitude(0.0)
    }

    pub fn with_sample_rate(mut self, sample_rate: u32) -> Self {
        self.sample_rate = sample_rate;
        self
    }

    pub fn with_frequency(mut self, frequency_hz: f32) -> Self {
        self.frequency_hz = frequency_hz;
        self
    }

    /// Peak amplitude as a fraction of full scale (0.0 = silence, 1.0 = full scale).
    pub fn with_amplitude(mut self, amplitude: f32) -> Self {
        self.amplitude = amplitude;
        self
    }

    pub fn with_ms_per_char(mut self, ms_per_char: u32) -> Self {
        self.ms_per_char = ms_per_char;
        self
    }

    pub fn with_max_samples(mut self, max_samples: usize) -> Self {
        self.max_samples = max_samples;
        self
    }

    /// Number of samples `synthesize` would produce for `text` (before the cap check).
    pub fn planned_samples(&self, text: &str) -> usize {
        let chars = text.chars().count().max(1) as u64;
        let samples = chars * self.ms_per_char as u64 * self.sample_rate as u64 / 1000;
        samples.max(1) as usize
    }
}

impl TtsProvider for MockTts {
    fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError> {
        if text.trim().is_empty() {
            return Err(SpeechError::Config("text is empty".to_string()));
        }
        if self.sample_rate == 0 {
            return Err(SpeechError::Config(
                "mock TTS sample rate must be non-zero".to_string(),
            ));
        }
        let planned = self.planned_samples(text);
        if planned > self.max_samples {
            return Err(SpeechError::limit(
                "synthesised samples",
                self.max_samples,
                planned,
            ));
        }
        let amp = self.amplitude.clamp(0.0, 1.0) as f64 * 32767.0;
        let freq = self.frequency_hz as f64;
        let sr = self.sample_rate as f64;
        let pcm16 = (0..planned)
            .map(|n| {
                if amp == 0.0 {
                    0
                } else {
                    let v = amp * (std::f64::consts::TAU * freq * n as f64 / sr).sin();
                    (v.round()).clamp(-32768.0, 32767.0) as i16
                }
            })
            .collect();
        Ok(AudioPcm {
            sample_rate: self.sample_rate,
            channels: 1,
            pcm16,
        })
    }
}
