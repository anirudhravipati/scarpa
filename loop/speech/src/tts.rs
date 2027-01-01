//! Text-to-speech providers:
//!
//! - [`WindowsTts`] on Windows via `Windows.Media.SpeechSynthesis` (SAPI / OneCore voices).
//! - [`SystemTts`] on macOS (`say`) and Linux (`espeak-ng`), using the OS system voice engine
//!   and the same [`TtsProvider`] contract.
//!
//! Both enumerate installed voices and the default voice, synthesise text to PCM16
//! **16 kHz mono** (the engine WAV is decoded with `decode_wav` and downmixed/resampled with
//! `to_16k_mono` when needed), use typed errors, and bound synthesis waits with a timeout and
//! cooperative cancellation. SystemTts runs the engine on a private, exclusive temp WAV that
//! is removed on every path (success, failure, timeout, cancellation). On unsupported
//! platforms the constructors return [`SpeechError::Unsupported`].

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::models::CancelToken;
use crate::{AudioPcm, SpeechError, TtsProvider, MAX_REPLY_SAMPLES_16K, MAX_WAV_BYTES};

/// Maximum input text length accepted by a TTS provider (Unicode scalar values).
/// `prepare_tts_text` clamps its chunk and total limits to this value.
pub const MAX_TTS_TEXT_CHARS: usize = 4000;
/// Default wall-clock timeout for one synthesis operation (WinRT async waits).
pub const DEFAULT_TTS_TIMEOUT_MS: u64 = 30_000;

/// One installed system voice.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VoiceInfo {
    /// Stable provider/engine voice id (used to select the voice: WinRT id on Windows,
    /// `say` voice name on macOS, `espeak-ng -v` voice/language code on Linux).
    pub id: String,
    pub display_name: String,
    /// BCP-47-ish language tag reported by the engine, e.g. `en-US` / `en-us`.
    pub language: String,
    pub gender: String,
    /// True for the provider's default voice.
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
        "Windows TTS (SAPI/OneCore) is only available on Windows; on macOS/Linux use SystemTts (say/espeak-ng) or MockTts for tests".to_string(),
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

/// Decode a provider WAV (16-bit PCM, any supported rate/channels) and convert it to the
/// phone pipeline format: PCM16 16 kHz mono, non-empty and under the reply audio cap.
fn provider_wav_to_16k(bytes: &[u8], label: &str) -> Result<AudioPcm, SpeechError> {
    let decoded = crate::wav::decode_wav(bytes).map_err(|e| {
        SpeechError::Synthesis(format!(
            "{label} WAV is not 16-bit PCM WAV: {}",
            e.reason()
        ))
    })?;
    let converted = crate::dsp::to_16k_mono(&decoded).map_err(|e| {
        SpeechError::Synthesis(format!(
            "{label} audio could not be converted to 16 kHz mono: {}",
            e.reason()
        ))
    })?;
    if converted.pcm16.is_empty() {
        return Err(SpeechError::Synthesis(format!(
            "{label} produced no audio samples"
        )));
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

// ---------------------------------------------------------------------------
// SystemTts: macOS `say` / Linux `espeak-ng`
// ---------------------------------------------------------------------------

/// Parse `say -v ?` output into voices.
///
/// Each line is `<name> <locale> # <comment>` (the comment and surrounding whitespace are
/// ignored); a leading `*` marks a default voice when present. Voice names may contain
/// spaces and qualifiers such as `(Premium)`. Lines without a trailing locale token
/// (headers, notes) are skipped. The voice id is the voice name (`say -v <name>`).
pub fn parse_say_voices_output(output: &str) -> Vec<VoiceInfo> {
    let mut voices = Vec::new();
    for raw in output.lines() {
        let mut head = match raw.split_once('#') {
            Some((before, _)) => before.trim(),
            None => raw.trim(),
        };
        if head.is_empty() {
            continue;
        }
        let mut is_default = false;
        if let Some(rest) = head.strip_prefix('*') {
            is_default = true;
            head = rest.trim();
        }
        let tokens: Vec<&str> = head.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let locale = tokens[tokens.len() - 1];
        let looks_like_locale = (locale.contains('_') || locale.contains('-'))
            && locale
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic());
        if !looks_like_locale {
            continue;
        }
        let name = tokens[..tokens.len() - 1].join(" ");
        if name.is_empty() {
            continue;
        }
        voices.push(VoiceInfo {
            id: name.clone(),
            display_name: name,
            language: locale.replace('_', "-"),
            gender: "unknown".to_string(),
            is_default,
        });
    }
    voices
}

/// Parse `espeak-ng --voices` output into voices.
///
/// Columns: `Pty Language Age/Gender VoiceName File [Other Languages]`. The header row and
/// malformed lines are skipped. The voice id is the language column (`espeak-ng -v <lang>`,
/// e.g. `en-us`); the display name is the engine voice name (e.g. `english-us`).
pub fn parse_espeak_voices_output(output: &str) -> Vec<VoiceInfo> {
    let mut voices = Vec::new();
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 5 {
            continue;
        }
        // Priority column is numeric; the header starts with "Pty".
        if !tokens[0].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let lang = tokens[1];
        if !lang
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let age_gender = tokens[2];
        let voice_name = tokens[3];
        let gender = match age_gender.to_ascii_uppercase().as_str() {
            "M" | "MALE" => "male",
            "F" | "FEMALE" => "female",
            _ => "unknown",
        };
        voices.push(VoiceInfo {
            id: lang.to_string(),
            display_name: voice_name.to_string(),
            language: lang.to_string(),
            gender: gender.to_string(),
            is_default: false,
        });
    }
    voices
}

/// Mark exactly one voice as default: honour an engine-reported default, else the first
/// voice matching one of `preferred_languages`, else the first English voice, else the
/// first installed voice.
fn mark_default_voice(mut voices: Vec<VoiceInfo>, preferred_languages: &[&str]) -> Vec<VoiceInfo> {
    if voices.is_empty() {
        return voices;
    }
    if let Some(existing) = voices.iter().position(|v| v.is_default) {
        for (i, v) in voices.iter_mut().enumerate() {
            v.is_default = i == existing;
        }
        return voices;
    }
    let chosen = preferred_languages
        .iter()
        .find_map(|want| {
            voices
                .iter()
                .position(|v| v.language.eq_ignore_ascii_case(want))
        })
        .or_else(|| {
            voices
                .iter()
                .position(|v| v.language.to_ascii_lowercase().starts_with("en"))
        })
        .unwrap_or(0);
    voices[chosen].is_default = true;
    voices
}

/// macOS `say` argv (excluding the program name):
/// `[-v <voice>] -o <tmp.wav> --data-format=LEI16@16000 [--] <text>`.
pub fn say_synthesize_args(voice: Option<&str>, tmp_wav: &Path, text: &str) -> Vec<OsString> {
    let mut args = Vec::new();
    if let Some(voice) = voice {
        args.push(OsString::from("-v"));
        args.push(OsString::from(voice));
    }
    args.push(OsString::from("-o"));
    args.push(tmp_wav.as_os_str().to_os_string());
    args.push(OsString::from("--data-format=LEI16@16000"));
    if text.starts_with('-') {
        args.push(OsString::from("--"));
    }
    args.push(OsString::from(text));
    args
}

/// Linux `espeak-ng` argv (excluding the program name):
/// `-w <tmp.wav> [-v <voice>] -s 165` (text is written to the child's stdin).
pub fn espeak_synthesize_args(voice: Option<&str>, tmp_wav: &Path) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-w"),
        tmp_wav.as_os_str().to_os_string(),
    ];
    if let Some(voice) = voice {
        args.push(OsString::from("-v"));
        args.push(OsString::from(voice));
    }
    args.push(OsString::from("-s"));
    args.push(OsString::from("165"));
    args
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SystemPlatform {
    MacOs,
    Linux,
    Unsupported,
}

impl SystemPlatform {
    fn current() -> Self {
        if cfg!(target_os = "macos") {
            SystemPlatform::MacOs
        } else if cfg!(target_os = "linux") {
            SystemPlatform::Linux
        } else {
            SystemPlatform::Unsupported
        }
    }

    fn engine_name(self) -> &'static str {
        match self {
            SystemPlatform::MacOs => "say",
            SystemPlatform::Linux => "espeak-ng",
            SystemPlatform::Unsupported => "unsupported",
        }
    }

    fn provider_label(self) -> &'static str {
        match self {
            SystemPlatform::MacOs => "macOS say",
            SystemPlatform::Linux => "espeak-ng",
            SystemPlatform::Unsupported => "system TTS",
        }
    }
}

fn unsupported_system() -> SpeechError {
    SpeechError::Unsupported(
        "SystemTts (`say` on macOS, `espeak-ng` on Linux) is only available on macOS and Linux; on Windows use WindowsTts (SAPI/OneCore) or MockTts for tests".to_string(),
    )
}

fn missing_binary_error(platform: SystemPlatform, program: &OsStr) -> SpeechError {
    let name = program.to_string_lossy().to_string();
    let hint = match platform {
        SystemPlatform::MacOs => "macOS ships `say`; check that /usr/bin is on PATH",
        SystemPlatform::Linux => {
            "install espeak-ng (for example `sudo apt install espeak-ng` or your distribution's package)"
        }
        SystemPlatform::Unsupported => "no system TTS engine is available on this platform",
    };
    SpeechError::Model {
        path: name.clone(),
        reason: format!("{name} was not found on PATH ({hint})"),
    }
}

/// Exclusive, unpredictable, private temp WAV path for a system TTS engine.
///
/// The path is reserved with `create_new(true)` (0600 mode on Unix) so a pre-existing file
/// or symlink is never followed or overwritten. The engine writes the WAV at this path and
/// the guard removes it on every path (success, error, timeout, cancellation); a hard
/// process crash can leave one random-named `.wav` in the OS temp directory.
struct TempWavPath {
    path: PathBuf,
}

impl TempWavPath {
    fn create() -> Result<Self, SpeechError> {
        let dir = std::env::temp_dir();
        let mut last: Option<(PathBuf, std::io::Error)> = None;
        for _ in 0..16 {
            let path = dir.join(format!(
                "scarpa-speech-tts-{}.wav",
                crate::util::random_suffix()
            ));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => {
                    drop(file);
                    return Ok(TempWavPath { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    last = Some((path, e));
                }
                Err(e) => return Err(SpeechError::io(&path, &e)),
            }
        }
        let (path, e) = last.expect("at least one attempt was made");
        Err(SpeechError::io_reason(
            &path,
            format!("could not create a unique private temp WAV after 16 attempts: {e}"),
        ))
    }
}

impl Drop for TempWavPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

const MAX_CAPTURED_ENGINE_BYTES: usize = 64 * 1024;
const ENGINE_POLL_INTERVAL: Duration = Duration::from_millis(10);

struct EngineOutput {
    success: bool,
    status: String,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl EngineOutput {
    fn stderr_tail(&self) -> String {
        let text = String::from_utf8_lossy(&self.stderr);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            "no diagnostics".to_string()
        } else {
            let chars: Vec<char> = trimmed.chars().collect();
            if chars.len() <= 400 {
                trimmed.to_string()
            } else {
                format!("…{}", chars[chars.len() - 400..].iter().collect::<String>())
            }
        }
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    tx: mpsc::Sender<Vec<u8>>,
) {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let remain = MAX_CAPTURED_ENGINE_BYTES.saturating_sub(kept.len());
                    if remain > 0 {
                        kept.extend_from_slice(&buf[..n.min(remain)]);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = tx.send(kept);
    });
}

fn collect_reader(rx: &mpsc::Receiver<Vec<u8>>, grace: Duration) -> Vec<u8> {
    rx.recv_timeout(grace).unwrap_or_default()
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn spawn_bounded(
    platform: SystemPlatform,
    program: &OsStr,
    args: &[OsString],
    stdin_text: Option<&str>,
    timeout_ms: u64,
    cancel: Option<&CancelToken>,
) -> Result<EngineOutput, SpeechError> {
    let engine = platform.engine_name();
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(missing_binary_error(platform, program))
        }
        Err(e) => {
            return Err(SpeechError::Synthesis(format!(
                "could not start {engine}: {e}"
            )))
        }
    };
    if let Some(text) = stdin_text {
        if let Some(mut stdin) = child.stdin.take() {
            // A short engine failure may close the pipe early; that is reported by the exit
            // status below, not as a write error here.
            let _ = stdin.write_all(text.as_bytes());
            let _ = stdin.flush();
        }
    }
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        spawn_reader(stdout, out_tx);
    } else {
        let _ = out_tx.send(Vec::new());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader(stderr, err_tx);
    } else {
        let _ = err_tx.send(Vec::new());
    }

    let started = Instant::now();
    let timeout_ms = timeout_ms.max(1);
    let deadline = started + Duration::from_millis(timeout_ms);
    let status = loop {
        if let Some(token) = cancel {
            if token.is_cancelled() {
                kill_and_reap(&mut child);
                let _ = collect_reader(&out_rx, Duration::from_millis(200));
                let _ = collect_reader(&err_rx, Duration::from_millis(200));
                return Err(SpeechError::Cancelled(format!(
                    "{engine} synthesis cancelled after {} ms",
                    started.elapsed().as_millis()
                )));
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_and_reap(&mut child);
                return Err(SpeechError::Synthesis(format!(
                    "waiting for {engine} failed: {e}"
                )));
            }
        }
        if Instant::now() >= deadline {
            kill_and_reap(&mut child);
            let _ = collect_reader(&out_rx, Duration::from_millis(200));
            let _ = collect_reader(&err_rx, Duration::from_millis(200));
            return Err(SpeechError::Timeout(format!(
                "{engine} did not finish within {timeout_ms} ms and was killed"
            )));
        }
        std::thread::sleep(ENGINE_POLL_INTERVAL);
    };
    let stdout = collect_reader(&out_rx, Duration::from_secs(2));
    let stderr = collect_reader(&err_rx, Duration::from_secs(2));
    let status_text = match status.code() {
        Some(code) => format!("exit code {code}"),
        None => "terminated by signal".to_string(),
    };
    Ok(EngineOutput {
        success: status.success(),
        status: status_text,
        stdout,
        stderr,
    })
}

fn run_voices(
    platform: SystemPlatform,
    program: &OsStr,
    timeout_ms: u64,
    cancel: Option<&CancelToken>,
) -> Result<Vec<VoiceInfo>, SpeechError> {
    let args: Vec<OsString> = match platform {
        SystemPlatform::MacOs => vec![OsString::from("-v"), OsString::from("?")],
        SystemPlatform::Linux => vec![OsString::from("--voices")],
        SystemPlatform::Unsupported => return Err(unsupported_system()),
    };
    let output = spawn_bounded(platform, program, &args, None, timeout_ms, cancel)?;
    if !output.success {
        return Err(SpeechError::Synthesis(format!(
            "{} voice listing failed ({}): {}",
            platform.engine_name(),
            output.status,
            output.stderr_tail()
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let voices = match platform {
        SystemPlatform::MacOs => parse_say_voices_output(&stdout),
        SystemPlatform::Linux => parse_espeak_voices_output(&stdout),
        SystemPlatform::Unsupported => return Err(unsupported_system()),
    };
    let preferred: &[&str] = match platform {
        SystemPlatform::MacOs => &["en-US"],
        SystemPlatform::Linux => &["en"],
        SystemPlatform::Unsupported => &[],
    };
    Ok(mark_default_voice(voices, preferred))
}

/// Cross-platform system TTS provider: macOS `say`, Linux `espeak-ng`.
#[derive(Debug, Clone)]
pub struct SystemTts {
    platform: SystemPlatform,
    program: OsString,
    voice: Option<VoiceInfo>,
    timeout_ms: u64,
    cancel: CancelToken,
}

impl SystemTts {
    fn base(
        platform: SystemPlatform,
        program: OsString,
        voice: Option<VoiceInfo>,
    ) -> Result<Self, SpeechError> {
        if platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        Ok(SystemTts {
            platform,
            program,
            voice,
            timeout_ms: DEFAULT_TTS_TIMEOUT_MS,
            cancel: CancelToken::new(),
        })
    }

    /// Provider using the current platform's engine and its default voice (validates that
    /// the engine binary and at least one voice are available).
    pub fn new() -> Result<Self, SpeechError> {
        let platform = SystemPlatform::current();
        if platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        let program = OsString::from(platform.engine_name());
        Self::with_program_and_voice_selector(platform, program, None)
    }

    /// Provider using an explicit engine program path (tests/custom installs) with the
    /// current platform's argument contract and default voice.
    pub fn with_program(program: impl Into<OsString>) -> Result<Self, SpeechError> {
        let platform = SystemPlatform::current();
        if platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        Self::with_program_and_voice_selector(platform, program.into(), None)
    }

    /// Provider using an explicit engine program path and a voice selected by id, display
    /// name or unique display-name substring.
    pub fn with_program_and_voice(
        program: impl Into<OsString>,
        selector: &str,
    ) -> Result<Self, SpeechError> {
        let platform = SystemPlatform::current();
        if platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        Self::with_program_and_voice_selector(platform, program.into(), Some(selector))
    }

    fn with_program_and_voice_selector(
        platform: SystemPlatform,
        program: OsString,
        selector: Option<&str>,
    ) -> Result<Self, SpeechError> {
        let voices = run_voices(platform, &program, DEFAULT_TTS_TIMEOUT_MS, None)?;
        let voice = match selector {
            Some(selector) => select_voice(&voices, selector)?,
            None => {
                if voices.is_empty() {
                    return Err(SpeechError::Config(format!(
                        "{} reported no installed voices",
                        platform.engine_name()
                    )));
                }
                voices
                    .iter()
                    .find(|v| v.is_default)
                    .cloned()
                    .unwrap_or_else(|| voices[0].clone())
            }
        };
        Self::base(platform, program, Some(voice))
    }

    /// Provider using a voice selected by id, display name or unique display-name substring.
    pub fn with_voice(selector: &str) -> Result<Self, SpeechError> {
        let platform = SystemPlatform::current();
        if platform == SystemPlatform::Unsupported {
            let _ = selector;
            return Err(unsupported_system());
        }
        let program = OsString::from(platform.engine_name());
        Self::with_program_and_voice_selector(platform, program, Some(selector))
    }

    /// Provider with an explicit voice and no selection check up front (the voice is
    /// checked at synthesis time and a missing voice is a typed error).
    pub fn from_voice_info(voice: VoiceInfo) -> Self {
        let platform = SystemPlatform::current();
        let program = OsString::from(platform.engine_name());
        SystemTts {
            platform,
            program,
            voice: Some(voice),
            timeout_ms: DEFAULT_TTS_TIMEOUT_MS,
            cancel: CancelToken::new(),
        }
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

    /// Share a cancellation token; a running engine child is killed and synthesis returns
    /// [`SpeechError::Cancelled`].
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }

    /// Configured synthesis timeout in milliseconds.
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// True when this platform has a built-in system TTS engine (macOS or Linux).
    pub fn platform_supported() -> bool {
        SystemPlatform::current() != SystemPlatform::Unsupported
    }

    /// The engine binary name for this platform (`say`, `espeak-ng`, or `unsupported`).
    pub fn engine_name() -> &'static str {
        SystemPlatform::current().engine_name()
    }

    /// All installed voices (`say -v ?` on macOS, `espeak-ng --voices` on Linux).
    pub fn voices() -> Result<Vec<VoiceInfo>, SpeechError> {
        let platform = SystemPlatform::current();
        if platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        run_voices(
            platform,
            OsStr::new(platform.engine_name()),
            DEFAULT_TTS_TIMEOUT_MS,
            None,
        )
    }

    /// The default voice (first engine-reported default, else a preferred language voice).
    pub fn default_voice() -> Result<VoiceInfo, SpeechError> {
        let voices = Self::voices()?;
        match voices.iter().find(|v| v.is_default) {
            Some(v) => Ok(v.clone()),
            None => voices
                .into_iter()
                .next()
                .ok_or_else(|| SpeechError::Config("no system voices are installed".to_string())),
        }
    }

    /// The voice this provider will use, when known.
    pub fn voice(&self) -> Option<&VoiceInfo> {
        self.voice.as_ref()
    }
}

impl TtsProvider for SystemTts {
    fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError> {
        validate_tts_text(text)?;
        if self.cancel.is_cancelled() {
            return Err(SpeechError::Cancelled(
                "synthesis cancelled before it started".to_string(),
            ));
        }
        if self.platform == SystemPlatform::Unsupported {
            return Err(unsupported_system());
        }
        // A voice selected earlier (or supplied via from_voice_info) must still be
        // installed: missing voice is a typed Config error, never a silent fallback.
        if let Some(wanted) = &self.voice {
            let voices =
                run_voices(self.platform, &self.program, self.timeout_ms, Some(&self.cancel))?;
            if !voices.iter().any(|v| v.id == wanted.id) {
                return Err(SpeechError::Config(format!(
                    "voice {:?} ({}) is not installed or no longer available",
                    wanted.display_name, wanted.id
                )));
            }
        }
        let temp = TempWavPath::create()?;
        let voice_id = self.voice.as_ref().map(|v| v.id.as_str());
        let (args, stdin_text) = match self.platform {
            SystemPlatform::MacOs => (
                say_synthesize_args(voice_id, &temp.path, text),
                None,
            ),
            SystemPlatform::Linux => (espeak_synthesize_args(voice_id, &temp.path), Some(text)),
            SystemPlatform::Unsupported => return Err(unsupported_system()),
        };
        let output = spawn_bounded(
            self.platform,
            &self.program,
            &args,
            stdin_text,
            self.timeout_ms,
            Some(&self.cancel),
        )?;
        if !output.success {
            return Err(SpeechError::Synthesis(format!(
                "{} failed ({}): {}",
                self.platform.engine_name(),
                output.status,
                output.stderr_tail()
            )));
        }
        let metadata = match fs::metadata(&temp.path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(SpeechError::Synthesis(format!(
                    "{} reported success but wrote no WAV file",
                    self.platform.engine_name()
                )))
            }
            Err(e) => return Err(SpeechError::io(&temp.path, &e)),
        };
        if !metadata.is_file() {
            return Err(SpeechError::Synthesis(format!(
                "{} output path is not a file",
                self.platform.engine_name()
            )));
        }
        if metadata.len() == 0 {
            return Err(SpeechError::Synthesis(format!(
                "{} wrote an empty WAV file",
                self.platform.engine_name()
            )));
        }
        if metadata.len() > MAX_WAV_BYTES as u64 {
            return Err(SpeechError::limit(
                "system TTS WAV bytes",
                MAX_WAV_BYTES,
                metadata.len() as usize,
            ));
        }
        let bytes = fs::read(&temp.path).map_err(|e| SpeechError::io(&temp.path, &e))?;
        provider_wav_to_16k(&bytes, self.platform.provider_label())
    }
}

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};

    use windows::core::{Error as WinError, HSTRING};
    use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
    use windows::Storage::Streams::{DataReader, InputStreamOptions};
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    use windows_future::{AsyncStatus, IAsyncOperation};

    use super::{provider_wav_to_16k, VoiceInfo};
    use crate::models::CancelToken;
    use crate::{AudioPcm, SpeechError, MAX_WAV_BYTES};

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
        provider_wav_to_16k(&bytes, "Windows TTS")
    }
}
