//! Speech pipeline for the bridge: push-to-talk decode → ASR → deterministic cleanup,
//! and reply text preparation → TTS → 16 kHz mono PCM ready for `SCV1` chunking.
//!
//! Mock mode is deterministic and offline (`MockAsr` / `MockTts`). Real ASR uses
//! `TranscribeCppAsr` with the selected model from the models directory/settings,
//! configured language and vocabulary, and `SCARPA_TRANSCRIBE_BIN`; real TTS uses
//! `WindowsTts` (SAPI/OneCore). Missing model/binary and engine failures are typed errors
//! that the bridge records in its error list and system transcript without crashing.

use std::path::Path;

use base64::Engine as _;
#[cfg(windows)]
use scarpa_speech::WindowsTts;
#[cfg(not(windows))]
use scarpa_speech::SystemTts;
use scarpa_speech::{
    cleanup, prepare_tts_text, resolve_active_model, resolve_model, synthesize_reply, AsrLanguage,
    AsrProvider, AudioPcm, CancelToken, CleanupOptions, CleanupResult, CleanupStyle, MockAsr,
    MockTts, SpeechError, Transcript, TranscribeCppAsr, TtsPrepOptions, TtsProvider,
    MAX_PTT_SAMPLES, MAX_REPLY_SAMPLES_16K, TARGET_SAMPLE_RATE,
};

use crate::error::{codes, BridgeError, BridgeResult};
use crate::relay::AudioUtterance;
use crate::settings::Settings;

/// Largest single phone utterance accepted from the relay (60 s PCM16 = 1.92 MB; cap 2 MiB).
pub const MAX_UTTERANCE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechMode {
    Mock,
    Real,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsMode {
    On,
    Off,
    Auto,
}

impl SpeechMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mock" => Some(SpeechMode::Mock),
            "real" => Some(SpeechMode::Real),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            SpeechMode::Mock => "mock",
            SpeechMode::Real => "real",
        }
    }
}

impl TtsMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" => Some(TtsMode::On),
            "off" => Some(TtsMode::Off),
            "auto" => Some(TtsMode::Auto),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            TtsMode::On => "on",
            TtsMode::Off => "off",
            TtsMode::Auto => "auto",
        }
    }
}

/// `--tts auto` follows the UI setting (`voice.enabled`); in `--speech mock` mode auto also
/// enables MockTts so the offline demo/tests exercise the voice loop without Windows voices.
pub fn effective_tts_enabled(mode: TtsMode, speech_mode: SpeechMode, settings: &Settings) -> bool {
    match mode {
        TtsMode::On => true,
        TtsMode::Off => false,
        TtsMode::Auto => settings.voice.enabled || speech_mode == SpeechMode::Mock,
    }
}

fn map_speech_error(e: SpeechError, config_phase: bool) -> BridgeError {
    let code = match &e {
        SpeechError::Cancelled(_) => codes::CANCELLED,
        SpeechError::Model { .. }
        | SpeechError::Config(_)
        | SpeechError::Unsupported(_)
        | SpeechError::Io { .. }
        | SpeechError::Usage(_)
            if config_phase =>
        {
            codes::SPEECH_UNAVAILABLE
        }
        _ => codes::SPEECH_FAILED,
    };
    BridgeError::new(code, e.to_string())
}

/// Vocabulary terms from the settings note (comma/newline/semicolon separated, bounded).
pub fn vocabulary_terms(note: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for part in note.split([',', ';', '\n', '\r']) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let bounded: String = t.chars().take(64).collect();
        if !terms.iter().any(|existing| existing == &bounded) {
            terms.push(bounded);
        }
        if terms.len() >= 64 {
            break;
        }
    }
    terms
}

#[derive(Debug, Clone)]
pub struct AsrSetup {
    pub bin: std::path::PathBuf,
    pub model: std::path::PathBuf,
    pub language: AsrLanguage,
    pub vocabulary: Vec<String>,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Resolve the real ASR binary/model/language/vocabulary. Does not spawn anything; typed
/// errors explain exactly what is missing (model not installed, binary not configured).
pub fn resolve_real_asr_setup(settings: &Settings, models_dir: &Path) -> BridgeResult<AsrSetup> {
    let language = AsrLanguage::parse(&settings.speech.language).map_err(|e| {
        BridgeError::new(codes::SPEECH_UNAVAILABLE, e.to_string())
    })?;
    let model_id = settings.speech.model_id.trim();
    let model = if !model_id.is_empty() {
        resolve_model(model_id, models_dir).map_err(|e| map_speech_error(e, true))?
    } else {
        match resolve_active_model(models_dir) {
            Ok(Some((_id, path))) => path,
            Ok(None) => {
                if let Some(env_model) = non_empty_env("SCARPA_TRANSCRIBE_MODEL") {
                    let p = std::path::PathBuf::from(env_model);
                    if !p.is_file() {
                        return Err(BridgeError::new(
                            codes::SPEECH_UNAVAILABLE,
                            format!(
                                "model file '{}' from SCARPA_TRANSCRIBE_MODEL does not exist",
                                p.display()
                            ),
                        ));
                    }
                    p
                } else {
                    return Err(BridgeError::new(
                        codes::SPEECH_UNAVAILABLE,
                        format!(
                            "no speech model configured: set speech.model_id in settings or install/activate a model in '{}' (or set SCARPA_TRANSCRIBE_MODEL); text prompts still work",
                            models_dir.display()
                        ),
                    ));
                }
            }
            Err(e) => return Err(map_speech_error(e, true)),
        }
    };
    let bin = if let Some(env_bin) = non_empty_env("SCARPA_TRANSCRIBE_BIN") {
        let p = std::path::PathBuf::from(env_bin);
        if !p.is_file() {
            return Err(BridgeError::new(
                codes::SPEECH_UNAVAILABLE,
                format!(
                    "transcribe.cpp binary '{}' from SCARPA_TRANSCRIBE_BIN does not exist; build transcribe.cpp and set SCARPA_TRANSCRIBE_BIN",
                    p.display()
                ),
            ));
        }
        p
    } else {
        let candidate = models_dir.join(format!(
            "transcribe-cli{}",
            std::env::consts::EXE_SUFFIX
        ));
        if candidate.is_file() {
            candidate
        } else {
            return Err(BridgeError::new(
                codes::SPEECH_UNAVAILABLE,
                "transcribe.cpp binary not configured: set SCARPA_TRANSCRIBE_BIN to the transcribe-cli executable; text prompts still work",
            ));
        }
    };
    if model_id.is_empty() && non_empty_env("SCARPA_TRANSCRIBE_MODEL").is_some() && !model.is_file() {
        return Err(BridgeError::new(
            codes::SPEECH_UNAVAILABLE,
            format!("speech model '{}' does not exist", model.display()),
        ));
    }
    let vocabulary = vocabulary_terms(&settings.speech.vocabulary_note);
    Ok(AsrSetup {
        bin,
        model,
        language,
        vocabulary,
    })
}

fn build_real_asr(
    settings: &Settings,
    models_dir: &Path,
    cancel: CancelToken,
) -> BridgeResult<TranscribeCppAsr> {
    let setup = resolve_real_asr_setup(settings, models_dir)?;
    let provider = TranscribeCppAsr::new(setup.bin, setup.model, setup.language)
        .map_err(|e| map_speech_error(e, true))?
        .with_vocabulary(setup.vocabulary)
        .with_cancel_token(cancel);
    Ok(provider)
}

/// Transcribe 16 kHz mono PCM16. Mock mode is deterministic; real mode resolves the model
/// and binary from settings/models dir/env. `cancel` kills a running transcribe-cli child.
pub fn transcribe_pcm(
    mode: SpeechMode,
    settings: &Settings,
    models_dir: &Path,
    pcm16_16k: &[i16],
    cancel: CancelToken,
) -> BridgeResult<Transcript> {
    match mode {
        SpeechMode::Mock => MockAsr::new()
            .transcribe(pcm16_16k)
            .map_err(|e| map_speech_error(e, false)),
        SpeechMode::Real => {
            let provider = build_real_asr(settings, models_dir, cancel)?;
            provider
                .transcribe(pcm16_16k)
                .map_err(|e| map_speech_error(e, false))
        }
    }
}

/// Apply the configured deterministic cleanup style to a raw transcript.
pub fn cleanup_transcript(
    raw: &str,
    settings: &Settings,
    detected_language: Option<&str>,
) -> BridgeResult<CleanupResult> {
    let style = CleanupStyle::parse(&settings.speech.cleanup_style)
        .map_err(|e| BridgeError::new(codes::SPEECH_FAILED, e.to_string()))?;
    let language: Option<String> = match settings.speech.language.as_str() {
        "en" => Some("en".to_string()),
        "zh" => Some("zh".to_string()),
        _ => detected_language.map(str::to_string),
    };
    let options = CleanupOptions::new(style).with_language(language.as_deref());
    Ok(cleanup(raw, &options))
}

/// Decode a codec-0 utterance (`pcm16_base64`) into 16 kHz mono samples with cap checks.
pub fn decode_utterance_pcm(utt: &AudioUtterance) -> BridgeResult<Vec<i16>> {
    let trimmed = utt.pcm16_base64.trim();
    if trimmed.is_empty() {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!("utterance {} has empty PCM16 audio", utt.id),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
        .map_err(|_| {
            BridgeError::new(
                codes::AUDIO_INVALID,
                format!("utterance {} pcm16_base64 is not valid base64", utt.id),
            )
        })?;
    if bytes.len() > MAX_UTTERANCE_BYTES {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!(
                "utterance {} PCM16 is {} bytes, above the {} byte cap",
                utt.id,
                bytes.len(),
                MAX_UTTERANCE_BYTES
            ),
        ));
    }
    if bytes.is_empty() {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!("utterance {} has zero PCM16 bytes", utt.id),
        ));
    }
    if bytes.len() % 2 != 0 {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!(
                "utterance {} PCM16 byte length {} is odd",
                utt.id,
                bytes.len()
            ),
        ));
    }
    let mut samples: Vec<i16> = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        samples.push(i16::from_le_bytes([pair[0], pair[1]]));
    }
    if utt.sample_rate == 0 {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!("utterance {} has sample_rate 0", utt.id),
        ));
    }
    if utt.sample_rate != TARGET_SAMPLE_RATE {
        let pcm = AudioPcm {
            sample_rate: utt.sample_rate,
            channels: 1,
            pcm16: samples,
        };
        let converted = pcm.to_16k_mono().map_err(|e| {
            BridgeError::new(codes::AUDIO_INVALID, format!("utterance {}: {e}", utt.id))
        })?;
        samples = converted.pcm16;
    }
    if samples.is_empty() {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!("utterance {} produced no samples", utt.id),
        ));
    }
    if samples.len() > MAX_PTT_SAMPLES {
        return Err(BridgeError::new(
            codes::AUDIO_INVALID,
            format!(
                "utterance {} is {:.1} s of audio, above the {} s cap",
                utt.id,
                samples.len() as f64 / TARGET_SAMPLE_RATE as f64,
                scarpa_speech::MAX_PTT_SECONDS
            ),
        ));
    }
    Ok(samples)
}

/// Prepared reply audio (16 kHz mono PCM16) ready for `SCV1` chunking.
#[derive(Debug, Clone)]
pub struct PreparedReplyAudio {
    pub pcm16: Vec<i16>,
    pub sample_rate: u32,
    pub duration_ms: u64,
}

/// Synthesize an agent reply: `prepare_tts_text` + provider (MockTts / WindowsTts).
pub fn prepare_reply_audio(
    mode: SpeechMode,
    settings: &Settings,
    reply_text: &str,
    cancel: CancelToken,
) -> BridgeResult<PreparedReplyAudio> {
    if reply_text.trim().is_empty() {
        return Err(BridgeError::new(
            codes::TTS_FAILED,
            "reply text is empty; nothing to synthesize",
        ));
    }
    let options = TtsPrepOptions::default();
    let prepared = prepare_tts_text(reply_text, &options);
    if prepared.chunks.is_empty() {
        return Err(BridgeError::new(
            codes::TTS_FAILED,
            "reply text is empty after TTS preparation (only markdown/code formatting)",
        ));
    }
    let audio: AudioPcm = match mode {
        SpeechMode::Mock => {
            let tts = MockTts::new();
            synthesize_reply(&tts, reply_text, &options)
                .map_err(|e| map_tts_error(e))?
                .audio
        }
        SpeechMode::Real => {
            let tts = build_real_tts_provider(settings.voice.voice_id.trim(), cancel)
                .map_err(|e| map_tts_error(e))?;
            synthesize_reply(tts.as_ref(), reply_text, &options)
                .map_err(|e| map_tts_error(e))?
                .audio
        }
    };
    if audio.pcm16.is_empty() {
        return Err(BridgeError::new(
            codes::TTS_FAILED,
            "TTS produced no audio samples",
        ));
    }
    if audio.pcm16.len() > MAX_REPLY_SAMPLES_16K {
        return Err(BridgeError::new(
            codes::TTS_FAILED,
            format!(
                "TTS reply audio is {} samples, above the {} sample cap",
                audio.pcm16.len(),
                MAX_REPLY_SAMPLES_16K
            ),
        ));
    }
    let duration_ms =
        (audio.pcm16.len() as u64 * 1000) / audio.sample_rate.max(1) as u64;
    Ok(PreparedReplyAudio {
        pcm16: audio.pcm16,
        sample_rate: audio.sample_rate,
        duration_ms,
    })
}

/// Platform-native real TTS provider: Windows SAPI/OneCore on Windows, `SystemTts`
/// (macOS `say`, Linux `espeak-ng`) elsewhere. A missing engine/voice is a typed error.
#[cfg(windows)]
fn build_real_tts_provider(
    voice_id: &str,
    cancel: CancelToken,
) -> Result<Box<dyn TtsProvider>, SpeechError> {
    let tts = if voice_id.is_empty() {
        WindowsTts::new()?
    } else {
        WindowsTts::with_voice(voice_id)?
    };
    Ok(Box::new(tts.with_cancel_token(cancel)))
}

#[cfg(not(windows))]
fn build_real_tts_provider(
    voice_id: &str,
    cancel: CancelToken,
) -> Result<Box<dyn TtsProvider>, SpeechError> {
    let tts = if voice_id.is_empty() {
        SystemTts::new()?
    } else {
        SystemTts::with_voice(voice_id)?
    };
    Ok(Box::new(tts.with_cancel_token(cancel)))
}

fn map_tts_error(e: SpeechError) -> BridgeError {
    match &e {
        SpeechError::Cancelled(_) => BridgeError::new(codes::CANCELLED, e.to_string()),
        _ => BridgeError::new(codes::TTS_FAILED, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocab_splits_and_dedupes() {
        let terms = vocabulary_terms("soffit, mullion; girih\nsoffit ,, archivolt");
        assert_eq!(terms, vec!["soffit", "mullion", "girih", "archivolt"]);
    }

    #[test]
    fn mock_transcribe_and_cleanup_are_deterministic() {
        let settings = Settings::default();
        let pcm = vec![0i16; 16000];
        let t = transcribe_pcm(
            SpeechMode::Mock,
            &settings,
            Path::new("."),
            &pcm,
            CancelToken::new(),
        )
        .unwrap();
        assert_eq!(t.text, "mock transcript (1000 ms)");
        let cleaned = cleanup_transcript(&t.text, &settings, t.language.as_deref()).unwrap();
        assert_eq!(cleaned.cleaned, "Mock transcript (1000 ms).");
        assert_eq!(cleaned.raw, "mock transcript (1000 ms)");
    }

    #[test]
    fn cleanup_style_from_settings_is_applied_and_verbatim_is_unchanged() {
        let mut settings = Settings::default();
        settings.speech.cleanup_style = "verbatim".into();
        let raw = "um draw a line at y zero";
        let cleaned = cleanup_transcript(raw, &settings, Some("en")).unwrap();
        assert_eq!(cleaned.cleaned, raw);
        settings.speech.cleanup_style = "polished".into();
        let cleaned = cleanup_transcript(raw, &settings, Some("en")).unwrap();
        assert_eq!(cleaned.cleaned, "Draw a line at y zero.");
    }

    #[test]
    fn empty_after_tts_preparation_is_typed_tts_error() {
        let err = prepare_reply_audio(
            SpeechMode::Mock,
            &Settings::default(),
            "```\ncode only\n```",
            CancelToken::new(),
        )
        .unwrap_err();
        assert_eq!(err.code, codes::TTS_FAILED);
        assert!(err.message.contains("empty after TTS preparation"));
    }

    #[test]
    fn missing_model_is_typed_and_real_tts_never_runs_off_windows_mock() {
        let settings = Settings {
            speech: crate::settings::SpeechSettings {
                model_id: "definitely-not-installed".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let dir = std::env::temp_dir();
        let err = resolve_real_asr_setup(&settings, &dir).unwrap_err();
        assert_eq!(err.code, codes::SPEECH_UNAVAILABLE);
        assert!(err.message.contains("not installed") || err.message.contains("model"));
        let audio = prepare_reply_audio(
            SpeechMode::Mock,
            &Settings::default(),
            "Done.",
            CancelToken::new(),
        )
        .unwrap();
        assert_eq!(audio.sample_rate, 16000);
        assert_eq!(audio.pcm16.len(), 1600); // 4 chars * 20 ms * 16 samples/ms
    }
}
