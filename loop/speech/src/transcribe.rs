//! transcribe.cpp ASR engine (preferred): GGUF models via the `transcribe-cli` binary.
//!
//! `transcribe.cpp` (Anomaly, MIT, <https://github.com/anomalyco/transcribe.cpp>) is the
//! GGUF/ggml speech engine used by Hex and Voxtype. This provider runs the upstream CLI as
//! a subprocess: no C++ build is needed to compile `scarpa-speech` itself, the binary and
//! model are configured at runtime:
//!
//! - binary: `SCARPA_TRANSCRIBE_BIN` or [`TranscribeCppAsr::new`]
//!   (build: `cmake -B build && cmake --build build --target transcribe-cli --config Release`)
//! - model: `SCARPA_TRANSCRIBE_MODEL` or [`TranscribeCppAsr::new`] (any GGUF model from
//!   `handy-computer/*`, e.g. downloaded with `scarpa-speech models download <id>`)
//! - optional vocabulary: `SCARPA_TRANSCRIBE_VOCABULARY` (comma-separated) or
//!   [`TranscribeCppAsr::with_vocabulary`], passed as `--vocabulary` so the model hears
//!   architectural terms correctly (models with the vocabulary feature).
//! - timeout: [`TranscribeCppAsr::with_timeout_ms`] / `SCARPA_TRANSCRIBE_TIMEOUT_MS`
//!   (default [`DEFAULT_TRANSCRIBE_TIMEOUT_MS`] = 120 s). On timeout the child is killed
//!   and reaped and the call returns [`SpeechError::Timeout`].
//! - cancellation: [`TranscribeCppAsr::with_cancel_token`] (a [`CancelToken`]; shared with
//!   the CLI's Ctrl+C handler). While cancelled the child is killed and reaped and the
//!   call returns [`SpeechError::Cancelled`].
//!
//! The child's stdout/stderr are drained by two reader threads and each stream is kept in
//! memory up to [`MAX_CAPTURED_STREAM_BYTES`] (64 KiB); excess bytes are discarded while
//! still draining so the child never blocks on a full pipe and a chatty binary cannot
//! exhaust memory.
//!
//! Honest limits: the CLI reads a 16 kHz mono WAV file, so each call writes a transient WAV
//! into the OS temp directory with an unpredictable name, created exclusively
//! (`create_new`, 0600 mode on Unix, never reopening a pre-existing path) and removed as
//! soon as the process exits or is killed (a hard process crash can leave one random-named
//! `.wav` behind in the OS temp directory). Output is the CLI's `text:` line, so language is
//! reported only when it was configured (`auto` reports `None`); this is turn-based, not
//! streaming.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::models::CancelToken;
use crate::{
    validate_asr_input, wav, AsrProvider, AsrLanguage, AudioPcm, SpeechError, Transcript,
    TARGET_SAMPLE_RATE,
};

pub const TRANSCRIBE_BIN_ENV: &str = "SCARPA_TRANSCRIBE_BIN";
pub const TRANSCRIBE_MODEL_ENV: &str = "SCARPA_TRANSCRIBE_MODEL";
pub const TRANSCRIBE_VOCABULARY_ENV: &str = "SCARPA_TRANSCRIBE_VOCABULARY";
/// Optional wall-clock timeout in milliseconds for one `transcribe-cli` run.
pub const TRANSCRIBE_TIMEOUT_ENV: &str = "SCARPA_TRANSCRIBE_TIMEOUT_MS";
/// Default per-call wall-clock timeout for `transcribe-cli` (2 minutes).
pub const DEFAULT_TRANSCRIBE_TIMEOUT_MS: u64 = 120_000;
/// Maximum bytes retained from each child stream (stdout / stderr); the rest is drained
/// and discarded.
pub const MAX_CAPTURED_STREAM_BYTES: usize = 64 * 1024;

const POLL_INTERVAL_MS: u64 = 10;
/// How long a normal (non-timeout) exit waits for the stdout/stderr reader threads to see
/// EOF before detaching them. Only a child that leaves a grandchild holding the inherited
/// pipe open can hit this bound; the direct `transcribe-cli` has no grandchildren.
const READER_JOIN_GRACE: Duration = Duration::from_secs(2);

/// transcribe.cpp CLI provider.
#[derive(Debug, Clone)]
pub struct TranscribeCppAsr {
    bin: PathBuf,
    model: PathBuf,
    language: AsrLanguage,
    vocabulary: Vec<String>,
    threads: Option<u32>,
    timeout_ms: u64,
    cancel: CancelToken,
}

impl TranscribeCppAsr {
    /// Create a provider from an explicit binary and model path; both must exist.
    /// Default timeout: [`DEFAULT_TRANSCRIBE_TIMEOUT_MS`]; no cancellation token set.
    pub fn new(
        bin: impl Into<PathBuf>,
        model: impl Into<PathBuf>,
        language: AsrLanguage,
    ) -> Result<Self, SpeechError> {
        let bin = bin.into();
        let model = model.into();
        if !bin.is_file() {
            return Err(SpeechError::model(
                &bin,
                "transcribe-cli binary not found; build transcribe.cpp (cmake -B build && cmake --build build --target transcribe-cli --config Release) and set SCARPA_TRANSCRIBE_BIN",
            ));
        }
        if !model.is_file() {
            return Err(SpeechError::model(
                &model,
                "transcribe.cpp GGUF model file not found; download one with `scarpa-speech models download <id>` or set SCARPA_TRANSCRIBE_MODEL",
            ));
        }
        Ok(TranscribeCppAsr {
            bin,
            model,
            language,
            vocabulary: Vec::new(),
            threads: None,
            timeout_ms: DEFAULT_TRANSCRIBE_TIMEOUT_MS,
            cancel: CancelToken::new(),
        })
    }

    /// Read configuration from the environment (`SCARPA_TRANSCRIBE_BIN`,
    /// `SCARPA_TRANSCRIBE_MODEL`, optional `SCARPA_TRANSCRIBE_VOCABULARY`,
    /// optional `SCARPA_TRANSCRIBE_TIMEOUT_MS`).
    pub fn from_env(language: AsrLanguage) -> Result<Self, SpeechError> {
        let bin = non_empty_env(TRANSCRIBE_BIN_ENV).ok_or_else(|| {
            SpeechError::Config(format!(
                "{TRANSCRIBE_BIN_ENV} is not set (path to transcribe-cli built from transcribe.cpp)"
            ))
        })?;
        let model = non_empty_env(TRANSCRIBE_MODEL_ENV).ok_or_else(|| {
            SpeechError::Config(format!(
                "{TRANSCRIBE_MODEL_ENV} is not set (path to a .gguf model, e.g. parakeet-unified-en-0.6b)"
            ))
        })?;
        let mut provider = Self::new(bin, model, language)?;
        if let Some(vocab) = non_empty_env(TRANSCRIBE_VOCABULARY_ENV) {
            provider.vocabulary = vocab
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Some(ms) = non_empty_env(TRANSCRIBE_TIMEOUT_ENV) {
            let parsed = ms.parse::<u64>().map_err(|_| {
                SpeechError::Config(format!(
                    "{TRANSCRIBE_TIMEOUT_ENV} must be a positive integer number of milliseconds (got {ms:?})"
                ))
            })?;
            if parsed == 0 {
                return Err(SpeechError::Config(format!(
                    "{TRANSCRIBE_TIMEOUT_ENV} must be greater than zero"
                )));
            }
            provider.timeout_ms = parsed;
        }
        Ok(provider)
    }

    /// True when both required environment variables are non-empty.
    pub fn env_configured() -> bool {
        non_empty_env(TRANSCRIBE_BIN_ENV).is_some() && non_empty_env(TRANSCRIBE_MODEL_ENV).is_some()
    }

    pub fn bin(&self) -> &Path {
        &self.bin
    }

    pub fn model(&self) -> &Path {
        &self.model
    }

    pub fn language(&self) -> AsrLanguage {
        self.language
    }

    /// Configured wall-clock timeout in milliseconds.
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    pub fn with_language(mut self, language: AsrLanguage) -> Self {
        self.language = language;
        self
    }

    /// Custom vocabulary terms passed to the engine as `--vocabulary` (models with the
    /// vocabulary feature use them; other models ignore them). Terms are joined with
    /// commas for the CLI, so a term must not contain a comma (split it into two terms).
    pub fn with_vocabulary<I, S>(mut self, terms: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.vocabulary = terms
            .into_iter()
            .map(Into::into)
            .map(|s: String| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self
    }

    /// Optional CPU thread count (`--threads N`).
    pub fn with_threads(mut self, threads: u32) -> Self {
        self.threads = if threads == 0 { None } else { Some(threads) };
        self
    }

    /// Wall-clock timeout for one `transcribe-cli` run in milliseconds. `0` resets the
    /// default ([`DEFAULT_TRANSCRIBE_TIMEOUT_MS`]); the timeout is never unbounded.
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = if timeout_ms == 0 {
            DEFAULT_TRANSCRIBE_TIMEOUT_MS
        } else {
            timeout_ms
        };
        self
    }

    /// Wall-clock timeout as a [`Duration`] (zero duration resets the default).
    pub fn with_timeout(self, timeout: Duration) -> Self {
        let ms = timeout.as_millis().min(u64::MAX as u128) as u64;
        self.with_timeout_ms(ms)
    }

    /// Share a cancellation token (e.g. set by a Ctrl+C handler or an agent interrupt);
    /// the running child is killed and reaped at the next poll (~10 ms).
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }

    /// The command-line arguments passed to `transcribe-cli` for `wav_path`.
    /// Arguments are passed as an argument vector (never through a shell), so paths with
    /// spaces, quotes, leading dashes or `&` stay single arguments.
    pub fn args_for(&self, wav_path: &Path) -> Vec<OsString> {
        let mut args: Vec<OsString> = Vec::new();
        args.push(OsString::from("-q"));
        args.push(OsString::from("-m"));
        args.push(self.model.as_os_str().to_os_string());
        if let Some(code) = self.language.code() {
            args.push(OsString::from("-l"));
            args.push(OsString::from(code));
        }
        if !self.vocabulary.is_empty() {
            args.push(OsString::from("--vocabulary"));
            args.push(OsString::from(self.vocabulary.join(",")));
        }
        if let Some(threads) = self.threads {
            args.push(OsString::from("--threads"));
            args.push(OsString::from(threads.to_string()));
        }
        args.push(wav_path.as_os_str().to_os_string());
        args
    }

    fn transcribe_pcm(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        let audio = AudioPcm {
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 1,
            pcm16: pcm16_16k.to_vec(),
        };
        let bytes = wav::encode_wav(&audio)?;
        // Exclusive, unpredictable temp file; the guard removes it on every return path.
        let temp = TempWav::create(&bytes)?;
        let output = self.run_cli(&temp.path);
        // Remove the transient WAV before inspecting output (TempWav::drop also covers
        // early returns from run_cli).
        drop(temp);
        let output = output?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = tail(&format!("{stderr}\n{stdout}"), 400);
            return Err(SpeechError::Recognition(format!(
                "transcribe-cli failed ({}): {detail}",
                status_text(&output.status)
            )));
        }
        match parse_transcribe_stdout(&stdout) {
            Some(text) => Ok(Transcript {
                text,
                language: self.language.code().map(|c| c.to_string()),
                duration_ms: pcm16_16k.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64,
            }),
            None => {
                let detail = tail(&stdout, 400);
                let suffix = if output.stdout_truncated {
                    format!("; stdout truncated to the first {MAX_CAPTURED_STREAM_BYTES} bytes")
                } else {
                    String::new()
                };
                Err(SpeechError::Recognition(format!(
                    "transcribe-cli output had no `text:` line (output: {detail}){suffix}"
                )))
            }
        }
    }

    /// Spawn `transcribe-cli`, drain stdout/stderr with bounded buffers, and wait for it
    /// with a wall-clock timeout and cooperative cancellation. The child is always killed
    /// and reaped on timeout/cancel (no zombies) and reader threads are joined.
    fn run_cli(&self, wav_path: &Path) -> Result<CliOutput, SpeechError> {
        let mut child = Command::new(&self.bin)
            .args(self.args_for(wav_path))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| SpeechError::io(&self.bin, &e))?;

        let stdout_handle = child
            .stdout
            .take()
            .map(|pipe| thread::spawn(move || read_bounded(pipe, MAX_CAPTURED_STREAM_BYTES)));
        let stderr_handle = child
            .stderr
            .take()
            .map(|pipe| thread::spawn(move || read_bounded(pipe, MAX_CAPTURED_STREAM_BYTES)));

        let started = Instant::now();
        let deadline = started + Duration::from_millis(self.timeout_ms);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => {
                    kill_and_reap(&mut child);
                    drop(stdout_handle);
                    drop(stderr_handle);
                    return Err(SpeechError::io(&self.bin, &e));
                }
            }
            if self.cancel.is_cancelled() {
                kill_and_reap(&mut child);
                // Detach the reader threads: they exit as soon as the killed child's pipe
                // write ends close. Joining them unboundedly would let a grandchild that
                // inherited the pipes (e.g. a Windows batch test helper's `ping`) delay return.
                drop(stdout_handle);
                drop(stderr_handle);
                return Err(SpeechError::Cancelled(format!(
                    "transcription cancelled after {} ms; transcribe-cli was killed",
                    started.elapsed().as_millis()
                )));
            }
            if Instant::now() >= deadline {
                kill_and_reap(&mut child);
                drop(stdout_handle);
                drop(stderr_handle);
                return Err(SpeechError::Timeout(format!(
                    "transcribe-cli did not finish within {} ms and was killed",
                    self.timeout_ms
                )));
            }
            thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        };

        let (stdout, stdout_truncated) = join_reader_bounded(stdout_handle, READER_JOIN_GRACE);
        let (stderr, stderr_truncated) = join_reader_bounded(stderr_handle, READER_JOIN_GRACE);
        Ok(CliOutput {
            status,
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
        })
    }
}

impl AsrProvider for TranscribeCppAsr {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        validate_asr_input(pcm16_16k)?;
        if self.cancel.is_cancelled() {
            return Err(SpeechError::Cancelled(
                "transcription cancelled before transcribe-cli was started".to_string(),
            ));
        }
        self.transcribe_pcm(pcm16_16k)
    }
}

struct CliOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_truncated: bool,
    #[allow(dead_code)]
    stderr_truncated: bool,
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

type ReaderResult = (Vec<u8>, bool);

/// Wait at most `grace` for a reader thread to finish; if it is still blocked in `read`
/// (a grandchild kept the inherited pipe open after the child exited), detach it and report
/// the stream as empty + truncated instead of hanging. On panic, also report empty+truncated.
fn join_reader_bounded(handle: Option<JoinHandle<ReaderResult>>, grace: Duration) -> ReaderResult {
    let Some(handle) = handle else {
        return (Vec::new(), false);
    };
    let deadline = Instant::now() + grace;
    loop {
        if handle.is_finished() {
            return handle.join().unwrap_or((Vec::new(), true));
        }
        if Instant::now() >= deadline {
            // Dropping the JoinHandle detaches the thread; it ends when the pipe closes.
            return (Vec::new(), true);
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Read a child stream to EOF, keeping at most `cap` bytes; bytes beyond the cap are
/// drained and discarded (the boolean reports truncation).
fn read_bounded<R: Read>(mut reader: R, cap: usize) -> ReaderResult {
    let mut kept: Vec<u8> = Vec::new();
    let mut truncated = false;
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if kept.len() < cap {
                    let take = (cap - kept.len()).min(n);
                    kept.extend_from_slice(&buf[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    (kept, truncated)
}

/// Parse `transcribe-cli` stdout: the first line starting with `text:` (the CLI prints
/// `text: (empty)` when the transcript is empty).
pub fn parse_transcribe_stdout(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("text:") {
            let text = rest.trim();
            return Some(if text == "(empty)" {
                String::new()
            } else {
                text.to_string()
            });
        }
    }
    None
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn tail(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    if chars.len() <= max_chars {
        return chars.into_iter().collect();
    }
    let skip = chars.len() - max_chars;
    format!("…{}", chars[skip..].iter().collect::<String>())
}

fn status_text(status: &ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("exit code {code}"),
        None => "terminated by signal".to_string(),
    }
}

/// Transient WAV file created with `create_new` (exclusive; never follows a pre-existing
/// path), an unpredictable random name, and 0600 permissions on Unix where supported.
/// Removed on drop (success, error, timeout, cancellation); a hard process kill can leave
/// the random-named file in the OS temp directory.
struct TempWav {
    path: PathBuf,
}

impl TempWav {
    fn create(bytes: &[u8]) -> Result<Self, SpeechError> {
        let dir = std::env::temp_dir();
        let mut last: Option<(PathBuf, std::io::Error)> = None;
        for _ in 0..16 {
            let path = dir.join(format!(
                "scarpa-speech-asr-{}.wav",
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
                Ok(mut file) => {
                    if let Err(e) = file.write_all(bytes).and_then(|_| file.flush()) {
                        drop(file);
                        let _ = fs::remove_file(&path);
                        return Err(SpeechError::io(&path, &e));
                    }
                    return Ok(TempWav { path });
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

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_wav_is_unique_exclusive_and_removed_on_drop() {
        let a = TempWav::create(b"one").unwrap();
        let b = TempWav::create(b"two").unwrap();
        assert_ne!(a.path, b.path);
        let name = a.path.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("scarpa-speech-asr-"));
        assert!(name.ends_with(".wav"));
        // 32 hex chars of random suffix between the prefix and extension.
        let suffix = &name["scarpa-speech-asr-".len()..name.len() - ".wav".len()];
        assert_eq!(suffix.len(), 32);
        assert!(suffix.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(a.path.is_file());
        assert_eq!(fs::read(&a.path).unwrap(), b"one");
        let a_path = a.path.clone();
        drop(a);
        assert!(!a_path.exists(), "temp WAV must be removed on drop");
        // Existing path at the same name would be refused by create_new (not followed);
        // a pre-existing file with the target name must contain our marker, not be overwritten.
        let probe_dir = std::env::temp_dir();
        let probe = probe_dir.join(format!(
            "scarpa-speech-asr-{}.wav",
            crate::util::random_suffix()
        ));
        fs::write(&probe, b"pre-existing").unwrap();
        let attempt = OpenOptions::new().write(true).create_new(true).open(&probe);
        assert!(attempt.is_err(), "create_new must refuse an existing path");
        assert_eq!(fs::read(&probe).unwrap(), b"pre-existing");
        let _ = fs::remove_file(&probe);
        let b_path = b.path.clone();
        drop(b);
        assert!(!b_path.exists());
    }

    #[test]
    fn bounded_reader_truncates_and_drains() {
        let data = vec![b'x'; 100_000];
        let (kept, truncated) = read_bounded(&data[..], 64);
        assert_eq!(kept.len(), 64);
        assert!(truncated);
        let small = b"text: hello";
        let (kept, truncated) = read_bounded(&small[..], 64);
        assert_eq!(kept, small);
        assert!(!truncated);
    }
}
