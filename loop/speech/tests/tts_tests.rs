//! Windows TTS tests: real voice enumeration + real PCM16 16 kHz mono synthesis on this
//! host; voice-selection unit tests; typed error cases.
//!
//! These are NOT mocked: `windows_tts_synthesizes_non_empty_valid_pcm` calls the real
//! `Windows.Media.SpeechSynthesis` API through WinRT and requires a non-empty, non-silent
//! 16 kHz mono PCM result. If a host has no TTS voices at all, the voice tests fail with a
//! clear message (no fake pass); synthesis itself needs no audio output device.

use std::time::{Duration, Instant};

use scarpa_speech::models::CancelToken;
use scarpa_speech::{
    check_reply_pcm, select_voice, SpeechError, TtsProvider, VoiceInfo, WindowsTts,
    DEFAULT_TTS_TIMEOUT_MS, MAX_REPLY_SAMPLES_16K,
};

fn fake_voices() -> Vec<VoiceInfo> {
    vec![
        VoiceInfo {
            id: "{id-zira}".to_string(),
            display_name: "Microsoft Zira Desktop".to_string(),
            language: "en-US".to_string(),
            gender: "female".to_string(),
            is_default: true,
        },
        VoiceInfo {
            id: "{id-david}".to_string(),
            display_name: "Microsoft David Desktop".to_string(),
            language: "en-US".to_string(),
            gender: "male".to_string(),
            is_default: false,
        },
        VoiceInfo {
            id: "{id-huihui}".to_string(),
            display_name: "Microsoft Huihui Desktop".to_string(),
            language: "zh-CN".to_string(),
            gender: "female".to_string(),
            is_default: false,
        },
    ]
}

#[test]
fn select_voice_matches_id_name_and_unique_substring() {
    let voices = fake_voices();
    assert_eq!(select_voice(&voices, "{id-david}").unwrap().display_name, "Microsoft David Desktop");
    assert_eq!(select_voice(&voices, "microsoft huihui desktop").unwrap().id, "{id-huihui}");
    assert_eq!(select_voice(&voices, "Zira").unwrap().id, "{id-zira}");
    assert_eq!(select_voice(&voices, "  zira  ").unwrap().id, "{id-zira}");
}

#[test]
fn select_voice_reports_missing_empty_and_ambiguous_typed() {
    let voices = fake_voices();
    match select_voice(&voices, "Nonexistent") {
        Err(SpeechError::Config(r)) => assert!(r.contains("not found") && r.contains("Zira")),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(matches!(select_voice(&voices, "  "), Err(SpeechError::Config(_))));
    match select_voice(&voices, "Microsoft") {
        Err(SpeechError::Config(r)) => assert!(r.contains("ambiguous")),
        other => panic!("expected ambiguous Config error, got {other:?}"),
    }
    assert!(matches!(select_voice(&[], "Zira"), Err(SpeechError::Config(_))));
}

#[cfg(windows)]
#[test]
fn windows_tts_lists_real_voices_and_default() {
    let voices = WindowsTts::voices().expect("Windows TTS voice enumeration must work on this host");
    assert!(!voices.is_empty(), "no Windows TTS voices installed");
    let defaults: Vec<_> = voices.iter().filter(|v| v.is_default).collect();
    assert_eq!(defaults.len(), 1, "exactly one default voice expected");
    let default = WindowsTts::default_voice().expect("default voice");
    assert!(default.is_default);
    assert_eq!(default.id, defaults[0].id);
    for v in &voices {
        assert!(!v.id.is_empty());
        assert!(!v.display_name.is_empty());
        assert!(!v.language.is_empty(), "voice {} has no language", v.display_name);
        assert!(matches!(v.gender.as_str(), "male" | "female" | "unknown"));
        assert!(v.label().contains(&v.display_name));
    }
    println!(
        "Windows voices ({}): {}",
        voices.len(),
        voices
            .iter()
            .map(|v| format!("{}{}", if v.is_default { "*" } else { "" }, v.label()))
            .collect::<Vec<_>>()
            .join("; ")
    );
}

#[cfg(windows)]
#[test]
fn windows_tts_synthesizes_non_empty_valid_pcm() {
    let tts = WindowsTts::new().expect("Windows TTS default provider");
    let text = "Hello architect. The soffit is two point four metres.";
    let start = std::time::Instant::now();
    let audio = tts.synthesize(text).expect("real Windows TTS synthesis must succeed");
    let elapsed_ms = start.elapsed().as_millis();
    assert_eq!(audio.sample_rate, 16_000, "must output 16 kHz PCM");
    assert_eq!(audio.channels, 1, "must output mono PCM");
    assert!(!audio.pcm16.is_empty(), "synthesis returned no PCM");
    check_reply_pcm(&audio).expect("valid reply PCM under the 2 MiB cap");
    assert!(audio.pcm16.len() <= MAX_REPLY_SAMPLES_16K);
    // Real speech is not silence: require meaningful energy.
    let non_zero = audio.pcm16.iter().filter(|&&s| s != 0).count();
    assert!(non_zero > audio.pcm16.len() / 2, "PCM is mostly zeros ({non_zero} non-zero of {})", audio.pcm16.len());
    let mean_sq: f64 = audio
        .pcm16
        .iter()
        .map(|&s| (s as f64) * (s as f64))
        .sum::<f64>()
        / audio.pcm16.len() as f64;
    let rms = mean_sq.sqrt();
    assert!(rms > 200.0, "PCM RMS {rms} is too quiet to be speech");
    // 4+ seconds of text at normal rate: at least 0.5 s of audio.
    let seconds = audio.pcm16.len() as f64 / 16_000.0;
    assert!(seconds > 0.5, "suspiciously short audio: {seconds} s");
    println!(
        "MEASURED windows tts: text={} chars -> {} samples ({:.2} s), {} bytes, synthesis {} ms, rms {:.0}",
        text.chars().count(),
        audio.pcm16.len(),
        seconds,
        audio.data_bytes(),
        elapsed_ms,
        rms
    );
}

#[cfg(windows)]
#[test]
fn windows_tts_with_selected_voice_synthesizes() {
    let voices = WindowsTts::voices().unwrap();
    // Pick the default voice explicitly by display name -> must produce audio too.
    let default = voices.iter().find(|v| v.is_default).unwrap().clone();
    let tts = WindowsTts::with_voice(&default.display_name).expect("select default voice by name");
    assert_eq!(tts.voice().unwrap().id, default.id);
    let audio = tts.synthesize("Yes.").expect("synthesis with selected voice");
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert!(!audio.pcm16.is_empty());

    // If another voice is installed, synthesise with it too.
    if let Some(other) = voices.iter().find(|v| v.id != default.id) {
        let tts2 = WindowsTts::with_voice(&other.id).expect("select other voice by id");
        let audio2 = tts2.synthesize("Yes.").expect("synthesis with second voice");
        assert!(!audio2.pcm16.is_empty());
        assert_eq!(audio2.sample_rate, 16_000);
        println!("selected second voice: {}", other.label());
    }

    // Unknown voice -> typed Config error at construction.
    match WindowsTts::with_voice("definitely-not-an-installed-voice-xyz") {
        Err(SpeechError::Config(r)) => assert!(r.contains("not found")),
        other => panic!("expected Config error, got {:?}", other.err()),
    }
}

#[cfg(windows)]
#[test]
fn windows_tts_typed_errors_for_bad_text() {
    let tts = WindowsTts::new().unwrap();
    for text in ["", "  \n\t "] {
        match tts.synthesize(text) {
            Err(SpeechError::Config(r)) => assert!(r.contains("empty")),
            other => panic!("expected Config error for {text:?}, got {other:?}"),
        }
    }
    let huge = "a".repeat(4001);
    match tts.synthesize(&huge) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, 4000);
            assert_eq!(got, 4001);
        }
        other => panic!("expected Limit error, got {:?}", other.err()),
    }
}

#[cfg(windows)]
#[test]
fn windows_tts_handles_chinese_text_if_a_chinese_voice_exists() {
    let voices = WindowsTts::voices().unwrap();
    let Some(zh) = voices.iter().find(|v| v.language.to_lowercase().starts_with("zh")) else {
        println!("SKIP: no Chinese Windows voice installed on this host");
        return;
    };
    let tts = WindowsTts::with_voice(&zh.id).unwrap();
    let audio = tts.synthesize("展示 檐口").expect("Chinese synthesis with a zh voice");
    assert_eq!(audio.sample_rate, 16_000);
    assert!(!audio.pcm16.is_empty());
}

#[cfg(windows)]
#[test]
fn windows_tts_timeout_and_cancel_are_typed_and_prompt() {
    assert_eq!(WindowsTts::new().unwrap().timeout_ms(), DEFAULT_TTS_TIMEOUT_MS);
    // timeout_ms(0) resets to the default; a small timeout is kept.
    let provider = WindowsTts::new()
        .unwrap()
        .with_timeout_ms(0)
        .with_timeout_ms(1);
    assert_eq!(provider.timeout_ms(), 1);

    // A real synthesis that cannot finish within 1 ms returns typed Timeout promptly
    // (the pending WinRT operation is cancelled via IAsyncInfo::Cancel).
    let long_text = "The quick brown fox jumps over the lazy dog. ".repeat(30);
    let start = Instant::now();
    let err = provider.synthesize(&long_text).expect_err("1 ms timeout must expire");
    let elapsed = start.elapsed();
    match err {
        SpeechError::Timeout(reason) => {
            assert!(reason.contains("did not finish within 1 ms"), "{reason}");
            assert!(reason.contains("synthesising") || reason.contains("reading"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(elapsed < Duration::from_secs(2), "timeout wait took {elapsed:?}");

    // The WinRT synthesizer is not left broken: a fresh default provider still synthesises.
    let fresh = WindowsTts::new().unwrap();
    let audio = fresh.synthesize("Yes.").expect("synthesis after a timed-out call works");
    assert_eq!(audio.sample_rate, 16_000);
    assert!(!audio.pcm16.is_empty());

    // Pre-cancelled token: typed Cancelled before any synthesis work.
    let pre = CancelToken::new();
    pre.cancel();
    let cancelled_provider = WindowsTts::new().unwrap().with_cancel_token(pre);
    let start = Instant::now();
    match cancelled_provider.synthesize("Hello architect.") {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("cancelled before"), "{reason}"),
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(start.elapsed() < Duration::from_millis(500));

    // Cancel while a long synthesis is in flight: returns Cancelled promptly.
    let cancel = CancelToken::new();
    let worker_provider = WindowsTts::new().unwrap().with_cancel_token(cancel.clone());
    let worker_text = "The quick brown fox jumps over the lazy dog. ".repeat(40);
    let handle = std::thread::spawn(move || {
        let start = Instant::now();
        let result = worker_provider.synthesize(&worker_text);
        (result, start.elapsed())
    });
    std::thread::sleep(Duration::from_millis(25));
    let cancel_at = Instant::now();
    cancel.cancel();
    let (result, total) = handle.join().unwrap();
    let cancel_latency = cancel_at.elapsed();
    match result {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("cancelled after"), "{reason}"),
        Err(SpeechError::Timeout(r)) => panic!("unexpected timeout while testing cancel: {r}"),
        Err(other) => panic!("expected Cancelled error, got {other:?}"),
        Ok(audio) => panic!(
            "synthesis of 1800 chars finished before cancel could be observed ({} samples in {:?})",
            audio.pcm16.len(),
            total
        ),
    }
    assert!(
        cancel_latency < Duration::from_secs(2),
        "cancel took {cancel_latency:?} (total {total:?})"
    );
}

#[cfg(not(windows))]
#[test]
fn windows_tts_is_unsupported_on_non_windows() {
    assert!(matches!(WindowsTts::new(), Err(SpeechError::Unsupported(_))));
    assert!(matches!(WindowsTts::voices(), Err(SpeechError::Unsupported(_))));
    match WindowsTts::with_voice("any") {
        Err(SpeechError::Unsupported(_)) => {}
        _ => panic!("expected Unsupported"),
    }
}

// ---------------------------------------------------------------------------
// SystemTts (macOS say / Linux espeak-ng): parsers + argv are tested on every platform;
// fake engine scripts run on Unix; the real engine test is cfg-gated per OS.
// ---------------------------------------------------------------------------

use scarpa_speech::tts::{
    espeak_synthesize_args, parse_espeak_voices_output, parse_say_voices_output,
    say_synthesize_args, SystemTts,
};

#[test]
fn system_say_voice_parser_handles_comments_enhanced_names_and_default_marker() {
    let output = "\
Alex                en_US    # Most people recognize me by my voice.
Agnes               de_DE    # German (Germany)
Ava (Premium)       en_US    # a premium voice
*Samantha           en_US    # default marker
Header line without locale
";
    let voices = parse_say_voices_output(output);
    assert_eq!(voices.len(), 4, "voices={voices:?}");
    assert_eq!(voices[0].id, "Alex");
    assert_eq!(voices[0].display_name, "Alex");
    assert_eq!(voices[0].language, "en-US");
    assert_eq!(voices[0].gender, "unknown");
    assert!(!voices[0].is_default);
    assert_eq!(voices[1].id, "Agnes");
    assert_eq!(voices[1].language, "de-DE");
    assert_eq!(voices[2].id, "Ava (Premium)");
    assert_eq!(voices[2].display_name, "Ava (Premium)");
    assert_eq!(voices[3].id, "Samantha");
    assert!(voices[3].is_default);
    // Empty/garbage output yields no voices, never a panic.
    assert!(parse_say_voices_output("").is_empty());
    assert!(parse_say_voices_output("just a header\n").is_empty());
}

#[test]
fn system_espeak_voice_parser_handles_header_rows_genders_and_variants() {
    let output = "\
Pty Language Age/Gender VoiceName          File                 Other Languages
 5  af             M  afrikaans            gm/af
 5  en             M  english              gm/en
 2  en-gb          M  english-b            gm/en-gb
 3  en-us          F  english-us           gm/en-us
 5  zh             F  chinese              gm/zh
not a row
";
    let voices = parse_espeak_voices_output(output);
    assert_eq!(voices.len(), 5, "voices={voices:?}");
    assert_eq!(voices[0].id, "af");
    assert_eq!(voices[0].display_name, "afrikaans");
    assert_eq!(voices[0].language, "af");
    assert_eq!(voices[0].gender, "male");
    assert_eq!(voices[1].id, "en");
    assert_eq!(voices[1].display_name, "english");
    assert_eq!(voices[2].id, "en-gb");
    assert_eq!(voices[2].display_name, "english-b");
    assert_eq!(voices[3].id, "en-us");
    assert_eq!(voices[3].gender, "female");
    assert_eq!(voices[4].id, "zh");
    assert!(voices.iter().all(|v| !v.is_default));
    assert!(parse_espeak_voices_output("Pty Language Age/Gender VoiceName File\n").is_empty());
    assert!(parse_espeak_voices_output("").is_empty());
}

#[test]
fn system_tts_argv_matches_platform_contract() {
    let tmp = std::path::Path::new("/tmp/scarpa-speech-tts-test.wav");
    let say: Vec<String> = say_synthesize_args(Some("Samantha"), tmp, "Hello architect.")
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        say,
        vec![
            "-v".to_string(),
            "Samantha".to_string(),
            "-o".to_string(),
            tmp.display().to_string(),
            "--data-format=LEI16@16000".to_string(),
            "Hello architect.".to_string(),
        ]
    );
    // Text that looks like an option is separated by `--`.
    let dash: Vec<String> = say_synthesize_args(Some("Samantha"), tmp, "-v evil")
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(dash[dash.len() - 2], "--");
    assert_eq!(dash[dash.len() - 1], "-v evil");
    // No voice: engine default (omits -v).
    let no_voice: Vec<String> = say_synthesize_args(None, tmp, "Hi")
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(no_voice[0], "-o");
    assert_eq!(no_voice[2], "--data-format=LEI16@16000");

    let espeak: Vec<String> = espeak_synthesize_args(Some("en-us"), tmp)
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        espeak,
        vec![
            "-w".to_string(),
            tmp.display().to_string(),
            "-v".to_string(),
            "en-us".to_string(),
            "-s".to_string(),
            "165".to_string(),
        ]
    );
    let espeak_default: Vec<String> = espeak_synthesize_args(None, tmp)
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        espeak_default,
        vec![
            "-w".to_string(),
            tmp.display().to_string(),
            "-s".to_string(),
            "165".to_string(),
        ]
    );
}

#[cfg(windows)]
#[test]
fn system_tts_is_unsupported_on_windows() {
    assert!(matches!(SystemTts::new(), Err(SpeechError::Unsupported(_))));
    assert!(matches!(SystemTts::voices(), Err(SpeechError::Unsupported(_))));
    assert!(matches!(
        SystemTts::with_voice("any"),
        Err(SpeechError::Unsupported(_))
    ));
    assert!(!SystemTts::platform_supported());
    assert_eq!(SystemTts::engine_name(), "unsupported");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod system_engine_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use tempfile::tempdir;

    /// Serializes tests that snapshot the shared OS temp directory for private TTS WAVs.
    static TTS_TEMP_GUARD: Mutex<()> = Mutex::new(());

    fn temp_tts_files() -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("scarpa-speech-tts-") && name.ends_with(".wav") {
                    names.push(name);
                }
            }
        }
        names
    }

    fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn fixture_wav(dir: &Path) -> PathBuf {
        let path = dir.join("fixture-22050.wav");
        // 22050 Hz mono forces the resample path to 16 kHz.
        let pcm: Vec<i16> = (0..4000)
            .map(|i| (((i as f32 * 0.05).sin() * 8000.0) as i16))
            .collect();
        let audio = scarpa_speech::AudioPcm {
            sample_rate: 22_050,
            channels: 1,
            pcm16: pcm,
        };
        scarpa_speech::wav::write_wav(&path, &audio).unwrap();
        path
    }

    /// Build a fake engine script for the current Unix platform. It answers the voice-list
    /// invocation and on synthesis copies a 22.05 kHz fixture WAV to the `-o`/`-w` path.
    fn fake_engine(dir: &Path, fixture: &Path, stdin_out: &Path, args_out: &Path) -> PathBuf {
        if cfg!(target_os = "macos") {
            let body = format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = \"-v\" ] && [ \"$2\" = \"?\" ]; then\n\
                   printf '* Samantha           en_US    # fake default\\n'\n\
                   exit 0\n\
                 fi\n\
                 out=\"\"\n\
                 while [ $# -gt 0 ]; do\n\
                   case \"$1\" in\n\
                     -o) out=\"$2\"; printf '%s\\n' \"$1 $2\" >> '{args}'; shift 2;;\n\
                     *) printf '%s\\n' \"$1\" >> '{args}'; shift;;\n\
                   esac\n\
                 done\n\
                 cp '{fixture}' \"$out\"\n",
                args = args_out.display(),
                fixture = fixture.display()
            );
            write_script(dir, "fake-say", &body)
        } else {
            let body = format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = \"--voices\" ]; then\n\
                   printf 'Pty Language Age/Gender VoiceName File Other Languages\\n 5  en             M  english              gm/en\\n'\n\
                   exit 0\n\
                 fi\n\
                 out=\"\"\n\
                 while [ $# -gt 0 ]; do\n\
                   case \"$1\" in\n\
                     -w) out=\"$2\"; printf '%s\\n' \"$1 $2\" >> '{args}'; shift 2;;\n\
                     *) printf '%s\\n' \"$1\" >> '{args}'; shift;;\n\
                   esac\n\
                 done\n\
                 cat > '{stdin}'\n\
                 cp '{fixture}' \"$out\"\n",
                args = args_out.display(),
                stdin = stdin_out.display(),
                fixture = fixture.display()
            );
            write_script(dir, "fake-espeak-ng", &body)
        }
    }

    #[test]
    fn system_tts_with_fake_engine_synthesizes_decodes_cleans_temp_and_passes_contract_args() {
        let _guard = TTS_TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempdir().unwrap();
        let fixture = fixture_wav(dir.path());
        let stdin_out = dir.path().join("stdin.txt");
        let args_out = dir.path().join("args.txt");
        let script = fake_engine(dir.path(), &fixture, &stdin_out, &args_out);
        let before = temp_tts_files();
        let tts = SystemTts::with_program(&script).expect("fake engine voices should load");
        assert_eq!(tts.voice().unwrap().id, if cfg!(target_os = "macos") { "Samantha" } else { "en" });
        let audio = tts.synthesize("Hello system TTS.").expect("fake synthesis");
        assert_eq!(audio.sample_rate, 16_000);
        assert_eq!(audio.channels, 1);
        assert!(!audio.pcm16.is_empty());
        check_reply_pcm(&audio).expect("valid 16 kHz mono reply PCM");
        let raw_args = fs::read_to_string(&args_out).unwrap();
        let mut args: Vec<String> = Vec::new();
        for line in raw_args.lines() {
            if let Some(path) = line.strip_prefix("-o ").or_else(|| line.strip_prefix("-w ")) {
                args.push(line[..2].to_string());
                args.push(path.to_string());
            } else {
                args.push(line.to_string());
            }
        }
        if cfg!(target_os = "macos") {
            assert_eq!(args.len(), 6, "args={args:?}");
            assert_eq!(args[0], "-v");
            assert_eq!(args[1], "Samantha");
            assert_eq!(args[2], "-o");
            assert!(
                args[3].contains("scarpa-speech-tts-") && args[3].ends_with(".wav"),
                "args={args:?}"
            );
            assert_eq!(args[4], "--data-format=LEI16@16000");
            assert_eq!(args[5], "Hello system TTS.");
        } else {
            assert_eq!(args.len(), 6, "args={args:?}");
            assert_eq!(args[0], "-w");
            assert!(
                args[1].contains("scarpa-speech-tts-") && args[1].ends_with(".wav"),
                "args={args:?}"
            );
            assert_eq!(args[2], "-v");
            assert_eq!(args[3], "en");
            assert_eq!(args[4], "-s");
            assert_eq!(args[5], "165");
            assert_eq!(
                fs::read_to_string(&stdin_out).unwrap(),
                "Hello system TTS.",
                "espeak text must be passed on stdin"
            );
        }
        let after = temp_tts_files();
        assert_eq!(before, after, "private temp WAV must be removed on success");
    }

    #[test]
    fn system_tts_missing_binary_is_typed_and_names_the_binary() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("no-such-tts-engine");
        match SystemTts::with_program(&missing) {
            Err(SpeechError::Model { path, reason }) => {
                assert!(path.contains("no-such-tts-engine"), "path={path}");
                assert!(reason.contains("no-such-tts-engine"), "reason={reason}");
                assert!(reason.contains("not found"), "reason={reason}");
            }
            other => panic!("expected Model error, got {other:?}"),
        }
    }

    #[test]
    fn system_tts_unknown_voice_is_typed_config() {
        let dir = tempdir().unwrap();
        let fixture = fixture_wav(dir.path());
        let stdin_out = dir.path().join("stdin.txt");
        let args_out = dir.path().join("args.txt");
        let script = fake_engine(dir.path(), &fixture, &stdin_out, &args_out);
        match SystemTts::with_program_and_voice(&script, "definitely-no-such-voice") {
            Err(SpeechError::Config(reason)) => {
                assert!(reason.contains("not found"), "reason={reason}");
            }
            other => panic!("expected Config error, got {other:?}"),
        }
    }

    #[test]
    fn system_tts_timeout_and_cancel_are_typed_and_clean_temp() {
        let _guard = TTS_TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempdir().unwrap();
        let script = if cfg!(target_os = "macos") {
            write_script(
                dir.path(),
                "slow-say",
                "#!/bin/sh\n\
                 if [ \"$1\" = \"-v\" ] && [ \"$2\" = \"?\" ]; then\n\
                   printf '* Samantha           en_US    # fake\\n'\n\
                   exit 0\n\
                 fi\n\
                 sleep 5\n",
            )
        } else {
            write_script(
                dir.path(),
                "slow-espeak-ng",
                "#!/bin/sh\n\
                 if [ \"$1\" = \"--voices\" ]; then\n\
                   printf 'Pty Language Age/Gender VoiceName File\\n 5  en             M  english              gm/en\\n'\n\
                   exit 0\n\
                 fi\n\
                 sleep 5\n",
            )
        };
        let before = temp_tts_files();
        let tts = SystemTts::with_program(&script)
            .unwrap()
            .with_timeout_ms(120);
        let start = Instant::now();
        match tts.synthesize("long text that must time out") {
            Err(SpeechError::Timeout(reason)) => {
                assert!(reason.contains("did not finish within 120 ms"), "{reason}");
            }
            other => panic!("expected Timeout, got {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(before, temp_tts_files(), "temp WAV removed on timeout");

        let cancel = CancelToken::new();
        let tts = SystemTts::with_program(&script)
            .unwrap()
            .with_timeout_ms(10_000)
            .with_cancel_token(cancel.clone());
        let handle = std::thread::spawn(move || tts.synthesize("cancel me"));
        std::thread::sleep(Duration::from_millis(250));
        let cancel_at = Instant::now();
        cancel.cancel();
        let result = handle.join().unwrap();
        match result {
            Err(SpeechError::Cancelled(reason)) => {
                assert!(reason.contains("cancelled"), "{reason}");
            }
            other => panic!("expected Cancelled, got {other:?}"),
        }
        assert!(cancel_at.elapsed() < Duration::from_secs(2));
        assert_eq!(before, temp_tts_files(), "temp WAV removed on cancel");
    }

    #[test]
    fn system_tts_real_engine_voices_and_synthesis_when_available() {
        // cfg-gated real engine: on Linux espeak-ng may not be installed, in which case the
        // typed missing-binary error is asserted (never a fake pass); macOS always has say.
        // Serialize with the fake-engine tests: real synthesis creates a transient private
        // temp WAV under the shared OS temp dir that those tests snapshot.
        let _guard = TTS_TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        match SystemTts::new() {
            Ok(tts) => {
                let voices = SystemTts::voices().expect("real system voice list");
                assert!(!voices.is_empty(), "no system voices installed");
                assert_eq!(
                    voices.iter().filter(|v| v.is_default).count(),
                    1,
                    "exactly one default voice expected: {voices:?}"
                );
                let default = SystemTts::default_voice().expect("default voice");
                assert!(default.is_default);
                assert_eq!(tts.voice().unwrap().id, default.id);
                let audio = tts
                    .synthesize("Hello architect. The soffit is two point four metres.")
                    .expect("real system TTS synthesis");
                assert_eq!(audio.sample_rate, 16_000);
                assert_eq!(audio.channels, 1);
                assert!(!audio.pcm16.is_empty());
                check_reply_pcm(&audio).expect("valid reply PCM");
                let non_zero = audio.pcm16.iter().filter(|&&s| s != 0).count();
                assert!(
                    non_zero > audio.pcm16.len() / 4,
                    "PCM is mostly zeros ({non_zero} non-zero of {})",
                    audio.pcm16.len()
                );
                println!(
                    "MEASURED system tts ({}): {} voices, {} samples, default {}",
                    SystemTts::engine_name(),
                    voices.len(),
                    audio.pcm16.len(),
                    default.label()
                );
            }
            Err(SpeechError::Model { path, reason }) => {
                assert!(
                    reason.contains("was not found on PATH"),
                    "unexpected missing-engine error: {path}: {reason}"
                );
                assert!(!path.is_empty());
                if cfg!(target_os = "macos") {
                    panic!("macOS say must exist: {path}: {reason}");
                }
                println!("SKIP system_tts_real_engine: espeak-ng not installed ({reason})");
            }
            Err(other) => panic!("unexpected SystemTts::new error: {other:?}"),
        }
    }
}
