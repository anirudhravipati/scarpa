//! Windows text-to-speech via `Windows.Media.SpeechSynthesis` (SAPI / OneCore voices).
//!
//! - Enumerates installed voices and the system default voice ([`WindowsTts::voices`],
//!   [`WindowsTts::default_voice`]).
//! - Synthesises text to PCM16 **16 kHz mono** ([`TtsProvider::synthesize`]): the WinRT
//!   stream is a WAV (PCM16, usually 16 kHz mono; other rates/channels are downmixed and
//!   linearly resampled to 16 kHz mono).
//! - Typed errors: [`SpeechError::Unsupported`] on non-Windows, [`SpeechError::Config`] for
//!   empty text / unknown or ambiguous voice, [`SpeechError::Synthesis`] for engine/WinRT
//!   failures, [`SpeechError::Limit`] for over-cap text or audio.
//!
//! Non-Windows builds compile the same API and return [`SpeechError::Unsupported`] until a
//! cross-platform provider (Piper / Kokoro via sherpa-onnx) is added.

use crate::models::CancelToken;
use crate::{AudioPcm, SpeechError, TtsProvider};

/// Maximum input text length accepted by a TTS provider (Unicode scalar values).
/// `prepare_tts_text` clamps its chunk and total limits to this value.
pub const MAX_TTS_TEXT_CHARS: usize = 4000;
/// Default wall-clock timeout for one synthesis operation (WinRT async waits).
pub const DEFAULT_TTS_TIMEOUT_MS: u64 = 30_000;

/// One installed system voice.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VoiceInfo {
    /// Stable WinRT voice id (used to select the voice).
    pub id: String,
    pub display_name: String,
    /// BCP-47-ish language tag reported by Windows, e.g. `en-US`.
    pub language: String,
    pub gender: String,
    /// True for the system default voice.
    pub is_default: bool,
}

impl VoiceInfo {
    pub fn label(&self) -> String {
        if self.language.is_empty() {
            format!("{} [{}]", self.display_name, self.gender)
        } else {
            format!("{} [{}] ({})", self.display_name, self.language, self.gender)
        }
    }
}

/// Resolve a user voice selector against the installed voices: exact id, exact display name
/// (case-insensitive), or unique case-insensitive display-name substring.
pub fn select_voice(
    voices: &[VoiceInfo],
    selector: &str,
) -> Result<VoiceInfo, SpeechError> {
    let needle = selector.trim();
    if needle.is_empty() {
        return Err(SpeechError::Config("voice selector is empty".to_string()));
    }
    if let Some(v) = voices.iter().find(|v| v.id == needle) {
        return Ok(v.clone());
    }
    let lower = needle.to_lowercase();
    if let Some(v) = voices
        .iter()
        .find(|v| v.display_name.to_lowercase() == lower)
    {
        return Ok(v.clone());
    }
    let matches: Vec<&VoiceInfo> = voices
        .iter()
        .filter(|v| v.display_name.to_lowercase().contains(&lower))
        .collect();
    match matches.len() {
        0 => {
            let available = if voices.is_empty() {
                "none".to_string()
            } else {
                voices
                    .iter()
                    .map(|v| format!("{:?}", v.display_name))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            Err(SpeechError::Config(format!(
                "voice {selector:?} not found (available: {available})"
            )))
        }
        1 => Ok(matches[0].clone()),
        _ => Err(SpeechError::Config(format!(
            "voice selector {selector:?} is ambiguous: matches {}",
            matches
                .iter()
                .map(|v| format!("{:?}", v.display_name))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Windows SAPI/OneCore text-to-speech provider.
#[derive(Debug, Clone)]
pub struct WindowsTts {
    voice: Option<VoiceInfo>,
    timeout_ms: u64,
    cancel: CancelToken,
}

impl WindowsTts {
    fn base(voice: Option<VoiceInfo>) -> Self {
        WindowsTts {
            voice,
            timeout_ms: DEFAULT_TTS_TIMEOUT_MS,
            cancel: CancelToken::new(),
        }
    }

    /// Provider using the system default voice (validates that Windows TTS is available).
    pub fn new() -> Result<Self, SpeechError> {
        #[cfg(windows)]
        {
            let voice = imp::default_voice()?;
            Ok(Self::base(Some(voice)))
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// Provider using a voice selected by id, display name or unique display-name substring.
    pub fn with_voice(selector: &str) -> Result<Self, SpeechError> {
        #[cfg(windows)]
        {
            let voices = imp::voices()?;
            let voice = select_voice(&voices, selector)?;
            Ok(Self::base(Some(voice)))
        }
        #[cfg(not(windows))]
        {
            let _ = selector;
            Err(unsupported())
        }
    }

    /// Provider with an explicit voice id and no selection check up front (the voice is
    /// looked up at synthesis time and a missing voice is a typed error).
    pub fn from_voice_info(voice: VoiceInfo) -> Self {
        Self::base(Some(voice))
    }

    /// Wall-clock timeout for one synthesis operation in milliseconds. `0` resets the
    /// default ([`DEFAULT_TTS_TIMEOUT_MS`]); the wait is never unbounded.
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = if timeout_ms == 0 {
            DEFAULT_TTS_TIMEOUT_MS
        } else {
            timeout_ms
        };
        self
    }

    /// Share a cancellation token; a pending WinRT operation is cancelled when the token
    /// is set and synthesis returns [`SpeechError::Cancelled`].
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }

    /// Configured synthesis timeout in milliseconds.
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// All installed voices. On Windows this calls WinRT; elsewhere `Unsupported`.
    pub fn voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        #[cfg(windows)]
        {
            imp::voices()
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// The system default voice.
    pub fn default_voice() -> Result<VoiceInfo, SpeechError> {
        #[cfg(windows)]
        {
            imp::default_voice()
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// The voice this provider will use, when known.
    pub fn voice(&self) -> Option<&VoiceInfo> {
        self.voice.as_ref()
    }
}

#[cfg(not(windows))]
fn unsupported() -> SpeechError {
    SpeechError::Unsupported(
        "Windows TTS (SAPI/OneCore) is only available on Windows; on this platform use a Piper or Kokoro provider (not implemented yet) or MockTts for tests".to_string(),
    )
}

impl TtsProvider for WindowsTts {
    fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError> {
        validate_tts_text(text)?;
        if self.cancel.is_cancelled() {
            return Err(SpeechError::Cancelled(
                "synthesis cancelled before it started".to_string(),
            ));
        }
        #[cfg(windows)]
        {
            imp::synthesize(text, self.voice.as_ref(), self.timeout_ms, &self.cancel)
        }
        #[cfg(not(windows))]
        {
            let _ = self.voice.as_ref();
            Err(unsupported())
        }
    }
}

pub(crate) fn validate_tts_text(text: &str) -> Result<(), SpeechError> {
    if text.trim().is_empty() {
        return Err(SpeechError::Config("text is empty".to_string()));
    }
    let chars = text.chars().count();
    if chars > MAX_TTS_TEXT_CHARS {
        return Err(SpeechError::limit(
            "TTS text characters",
            MAX_TTS_TEXT_CHARS,
            chars,
        ));
    }
    Ok(())
}

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};

    use windows::core::{Error as WinError, HSTRING};
    use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
    use windows::Storage::Streams::{DataReader, InputStreamOptions};
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    use windows_future::{AsyncStatus, IAsyncOperation};

    use super::VoiceInfo;
    use crate::models::CancelToken;
    use crate::{AudioPcm, SpeechError, MAX_REPLY_SAMPLES_16K, MAX_WAV_BYTES};

    fn syn(context: &str, err: WinError) -> SpeechError {
        SpeechError::Synthesis(format!("{context}: {err}"))
    }

    /// Wait for a WinRT async operation with a wall-clock timeout and cooperative cancel.
    /// Polls `Status()` every 10 ms instead of an unbounded `join()`; on timeout or cancel
    /// the operation is cancelled via `IAsyncInfo::Cancel` and a typed error is returned.
    /// Once the operation reports `Completed` the caller's `join()` returns immediately.
    fn wait_bounded<T: windows::core::RuntimeType + 'static>(
        operation: &IAsyncOperation<T>,
        timeout_ms: u64,
        cancel: &CancelToken,
        what: &str,
    ) -> Result<(), SpeechError> {
        let started = Instant::now();
        let deadline = started + Duration::from_millis(timeout_ms);
        loop {
            let status = operation
                .Status()
                .map_err(|e| syn(&format!("polling status while {what}"), e))?;
            if status == AsyncStatus::Completed {
                return Ok(());
            }
            if status == AsyncStatus::Canceled {
                return Err(SpeechError::Cancelled(format!(
                    "{what} was canceled by the system"
                )));
            }
            if status == AsyncStatus::Error {
                let code = operation
                    .ErrorCode()
                    .map(|h| format!("{}", h.0))
                    .unwrap_or_else(|_| "unknown".to_string());
                return Err(SpeechError::Synthesis(format!(
                    "{what} failed with an error status (HRESULT {code})"
                )));
            }
            // Started (or any non-terminal state): check cancel and deadline.
            if cancel.is_cancelled() {
                let _ = operation.Cancel();
                return Err(SpeechError::Cancelled(format!(
                    "{what} cancelled after {} ms",
                    started.elapsed().as_millis()
                )));
            }
            if Instant::now() >= deadline {
                let _ = operation.Cancel();
                return Err(SpeechError::Timeout(format!(
                    "{what} did not finish within {timeout_ms} ms and was canceled"
                )));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Initialise the WinRT apartment for this thread (MTA). `S_FALSE` (already initialised)
    /// and `RPC_E_CHANGED_MODE` (thread already in an STA, e.g. a UI thread) are accepted;
    /// WinRT calls work from both.
    fn init_winrt() -> Result<(), SpeechError> {
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(()),
            Err(e) => {
                // RPC_E_CHANGED_MODE = 0x80010106
                const RPC_E_CHANGED_MODE: i32 = -2147417850;
                if e.code().0 == RPC_E_CHANGED_MODE {
                    Ok(())
                } else {
                    Err(syn("Windows Runtime initialization failed", e))
                }
            }
        }
    }

    fn voice_info(v: &VoiceInformation, default_id: Option<&str>) -> Result<VoiceInfo, SpeechError> {
        let id = v.Id().map_err(|e| syn("reading voice id", e))?.to_string();
        let display_name = v
            .DisplayName()
            .map_err(|e| syn("reading voice display name", e))?
            .to_string();
        let language = v
            .Language()
            .map_err(|e| syn("reading voice language", e))?
            .to_string();
        let gender = match v.Gender().map_err(|e| syn("reading voice gender", e))?.0 {
            0 => "male",
            1 => "female",
            _ => "unknown",
        }
        .to_string();
        let is_default = default_id.map(|d| d == id).unwrap_or(false);
        Ok(VoiceInfo {
            id,
            display_name,
            language,
            gender,
            is_default,
        })
    }

    pub fn default_voice() -> Result<VoiceInfo, SpeechError> {
        init_winrt()?;
        let v = SpeechSynthesizer::DefaultVoice().map_err(|e| syn("enumerating default voice", e))?;
        let id = v.Id().map_err(|e| syn("reading voice id", e))?.to_string();
        voice_info(&v, Some(&id))
    }

    pub fn voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        init_winrt()?;
        let default = SpeechSynthesizer::DefaultVoice().map_err(|e| syn("enumerating default voice", e))?;
        let default_id = default
            .Id()
            .map_err(|e| syn("reading default voice id", e))?
            .to_string();
        let all = SpeechSynthesizer::AllVoices().map_err(|e| syn("enumerating voices", e))?;
        let count = all.Size().map_err(|e| syn("counting voices", e))?;
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let v = all.GetAt(i).map_err(|e| syn("reading voice", e))?;
            out.push(voice_info(&v, Some(&default_id))?);
        }
        Ok(out)
    }

    fn select_installed_voice(
        synth: &SpeechSynthesizer,
        wanted: &VoiceInfo,
    ) -> Result<(), SpeechError> {
        let all = SpeechSynthesizer::AllVoices().map_err(|e| syn("enumerating voices", e))?;
        let count = all.Size().map_err(|e| syn("counting voices", e))?;
        for i in 0..count {
            let v = all.GetAt(i).map_err(|e| syn("reading voice", e))?;
            let id = v.Id().map_err(|e| syn("reading voice id", e))?.to_string();
            if id == wanted.id {
                synth.SetVoice(&v).map_err(|e| syn("selecting voice", e))?;
                return Ok(());
            }
        }
        Err(SpeechError::Config(format!(
            "voice {:?} ({}) is no longer installed",
            wanted.display_name, wanted.id
        )))
    }

    pub fn synthesize(
        text: &str,
        voice: Option<&VoiceInfo>,
        timeout_ms: u64,
        cancel: &CancelToken,
    ) -> Result<AudioPcm, SpeechError> {
        init_winrt()?;
        let synth = SpeechSynthesizer::new().map_err(|e| syn("creating the speech synthesizer", e))?;
        if let Some(wanted) = voice {
            select_installed_voice(&synth, wanted)?;
        }
        let operation = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))
            .map_err(|e| syn("starting synthesis", e))?;
        wait_bounded(&operation, timeout_ms, cancel, "synthesising the text")?;
        let stream = operation.join().map_err(|e| syn("synthesizing text", e))?;
        let size = stream.Size().map_err(|e| syn("reading stream size", e))? as usize;
        if size == 0 {
            return Err(SpeechError::Synthesis(
                "Windows TTS returned an empty stream".to_string(),
            ));
        }
        if size > MAX_WAV_BYTES {
            return Err(SpeechError::limit("Windows TTS stream bytes", MAX_WAV_BYTES, size));
        }
        let input = stream
            .GetInputStreamAt(0)
            .map_err(|e| syn("reading synthesis stream", e))?;
        let reader = DataReader::CreateDataReader(&input)
            .map_err(|e| syn("creating stream reader", e))?;
        reader
            .SetInputStreamOptions(InputStreamOptions::None)
            .map_err(|e| syn("configuring stream reader", e))?;
        let mut bytes = vec![0u8; size];
        let mut offset = 0usize;
        while offset < size {
            let want = (size - offset) as u32;
            let load_operation = reader
                .LoadAsync(want)
                .map_err(|e| syn("reading synthesis stream", e))?;
            wait_bounded(
                &load_operation,
                timeout_ms,
                cancel,
                "reading the synthesis stream",
            )?;
            let loaded = load_operation
                .join()
                .map_err(|e| syn("reading synthesis stream", e))? as usize;
            if loaded == 0 {
                break;
            }
            let take = loaded.min(size - offset);
            reader
                .ReadBytes(&mut bytes[offset..offset + take])
                .map_err(|e| syn("reading synthesis bytes", e))?;
            offset += take;
        }
        if offset != size {
            return Err(SpeechError::Synthesis(format!(
                "Windows TTS stream ended early: got {offset} of {size} bytes"
            )));
        }
        let decoded = crate::wav::decode_wav(&bytes).map_err(|e| {
            SpeechError::Synthesis(format!(
                "Windows TTS stream is not 16-bit PCM WAV: {}",
                e.reason()
            ))
        })?;
        let converted = crate::dsp::to_16k_mono(&decoded).map_err(|e| {
            SpeechError::Synthesis(format!(
                "Windows TTS audio could not be converted to 16 kHz mono: {}",
                e.reason()
            ))
        })?;
        if converted.pcm16.is_empty() {
            return Err(SpeechError::Synthesis(
                "Windows TTS produced no audio samples".to_string(),
            ));
        }
        if converted.pcm16.len() > MAX_REPLY_SAMPLES_16K {
            return Err(SpeechError::limit(
                "reply audio samples",
                MAX_REPLY_SAMPLES_16K,
                converted.pcm16.len(),
            ));
        }
        Ok(converted)
    }
}
