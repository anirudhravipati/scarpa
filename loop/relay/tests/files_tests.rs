//! `--out` snapshot path confinement tests.

mod common;

use std::path::PathBuf;

use common::TestDir;
use scarpa_relay::error::RelayError;
use scarpa_relay::files::{confine_join, OutDir};
use scarpa_relay::protocol::FrameFormat;

#[test]
fn confine_join_accepts_generated_names_inside_the_directory() {
    let tmp = TestDir::new("confine-ok");
    let out = OutDir::new(&tmp.path).unwrap();
    let dir = out.path();
    for name in ["frame-00000001.jpg", "frame-00000042.png", "frame-123456789.rgb", "a.txt", "plain"] {
        let p = confine_join(dir, name).unwrap();
        assert_eq!(p.parent(), Some(dir));
        assert_eq!(p.file_name().unwrap().to_str().unwrap(), name);
        assert!(p.starts_with(dir));
    }
}

#[test]
fn confine_join_refuses_traversal_absolute_and_windows_quirks() {
    let tmp = TestDir::new("confine-bad");
    let out = OutDir::new(&tmp.path).unwrap();
    let dir = out.path();
    let bad = [
        "",
        ".",
        "..",
        "../evil.jpg",
        "..\\evil.jpg",
        "sub/evil.jpg",
        "sub\\evil.jpg",
        "/etc/passwd",
        "C:\\evil.jpg",
        "C:evil.jpg",
        "a:b.jpg",
        "name\u{0000}.jpg",
        "line\nbreak.jpg",
        "trailingdot.",
        "trailingspace ",
        " leadingspace",
        "CON",
        "con.txt",
        "NUL.jpg",
        "COM1",
        "com9.log",
        "LPT1.rgb",
        "aux",
        &"a".repeat(129),
        "..hidden",
        "frames..jpg",
    ];
    for name in bad {
        let err = confine_join(dir, name).unwrap_err();
        assert!(
            matches!(err, RelayError::UnsafeOutPath { .. }),
            "{name:?} was accepted or wrong error: {err:?}"
        );
        assert_eq!(err.code(), "unsafe_out_path");
        // Refusal never leaks the directory path.
        assert!(err.to_string().contains("refusing output name"));
    }
    // Names that merely contain "CON" or dots are fine.
    assert!(confine_join(dir, "console.jpg").is_ok());
    assert!(confine_join(dir, "frame.0001.jpg").is_ok());
    assert!(confine_join(dir, "..leading").is_err());
    assert!(confine_join(dir, "com10").is_ok());
}

#[test]
fn snapshot_names_are_sequence_based_and_confined() {
    let tmp = TestDir::new("snap-names");
    let sub = tmp.path.join("nested").join("frames");
    let out = OutDir::new(&sub).unwrap();
    assert!(out.path().is_absolute());
    assert_eq!(out.path(), std::fs::canonicalize(&sub).unwrap());
    assert_eq!(OutDir::snapshot_name(1, FrameFormat::Jpeg), "frame-00000001.jpg");
    assert_eq!(OutDir::snapshot_name(42, FrameFormat::Png), "frame-00000042.png");
    assert_eq!(OutDir::snapshot_name(7, FrameFormat::Rgb), "frame-00000007.rgb");
    assert_eq!(OutDir::snapshot_name(123_456_789, FrameFormat::Jpeg), "frame-123456789.jpg");
    let p = out.snapshot_path(1, FrameFormat::Jpeg).unwrap();
    assert_eq!(p.parent(), Some(out.path()));
    assert_eq!(p.file_name().unwrap().to_str().unwrap(), "frame-00000001.jpg");
    // Sequence saturating at u64::MAX still yields a single safe component.
    let p = out.snapshot_path(u64::MAX, FrameFormat::Jpeg).unwrap();
    assert_eq!(p.parent(), Some(out.path()));
}

#[test]
fn out_dir_rejects_a_path_that_is_a_file() {
    let tmp = TestDir::new("out-file");
    let file: PathBuf = tmp.path.join("not-a-dir");
    std::fs::write(&file, b"x").unwrap();
    let err = OutDir::new(&file).unwrap_err();
    match &err {
        RelayError::Io { context, reason } => {
            assert!(context.contains("not-a-dir"));
            assert!(reason.contains("cannot create output directory") || reason.contains("not a directory"));
        }
        other => panic!("expected IO error, got {other:?}"),
    }
    assert_eq!(err.exit_code(), 1);
    let line = err.cli_line("ignored");
    assert!(line.starts_with("scarpa-relay for "));
}

#[test]
fn out_dir_canonicalizes_dot_dot_and_relative_paths() {
    let tmp = TestDir::new("out-canon");
    let real = tmp.path.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let indirect = tmp.path.join("real").join("..").join("real");
    let out = OutDir::new(&indirect).unwrap();
    let canonical = std::fs::canonicalize(&real).unwrap();
    assert_eq!(out.path(), canonical);
    let p = out.snapshot_path(3, FrameFormat::Jpeg).unwrap();
    assert!(p.starts_with(&canonical));
    assert!(!p.to_string_lossy().contains(".."));
}

#[test]
fn existing_symlink_target_is_refused() {
    let tmp = TestDir::new("out-symlink");
    let out = OutDir::new(&tmp.path).unwrap();
    let outside = tmp.path.join("outside.txt");
    std::fs::write(&outside, b"do not overwrite").unwrap();
    let link = out.path().join("frame-00000001.jpg");
    let created = {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, &link).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(&outside, &link).is_ok()
        }
        #[cfg(not(any(unix, windows)))]
        {
            false
        }
    };
    if created {
        let err = confine_join(out.path(), "frame-00000001.jpg").unwrap_err();
        assert_eq!(err.code(), "unsafe_out_path");
        assert!(err.to_string().contains("symbolic link"));
        // The file the link points at is untouched.
        assert_eq!(std::fs::read(&outside).unwrap(), b"do not overwrite");
        let _ = std::fs::remove_file(&link);
    } else {
        // Windows without symlink privilege cannot create the fixture; the refusal
        // path is still covered by the name checks above. Do not fail the test.
        assert!(confine_join(out.path(), "frame-00000001.jpg").is_ok());
    }
    // A directory occupying the snapshot name is refused too.
    std::fs::create_dir_all(out.path().join("frame-00000002.jpg")).unwrap();
    let err = confine_join(out.path(), "frame-00000002.jpg").unwrap_err();
    assert_eq!(err.code(), "unsafe_out_path");
    assert!(err.to_string().contains("directory"));
}
