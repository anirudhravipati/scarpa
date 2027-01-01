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

#[tokio::test]
async fn atomic_snapshot_write_persists_replaces_and_leaves_no_temp_files() {
    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
    let tmp = TestDir::new("atomic-ok");
    let out = OutDir::new(&tmp.path).unwrap();
    let p = out
        .write_snapshot_atomic(1, FrameFormat::Jpeg, b"first-frame")
        .await
        .unwrap();
    assert_eq!(p.file_name().unwrap().to_str().unwrap(), "frame-00000001.jpg");
    assert_eq!(std::fs::read(&p).unwrap(), b"first-frame");
    assert_eq!(names(out.path()), vec!["frame-00000001.jpg"]);

    // Replacing an existing final file is atomic and leaves no temp sibling behind.
    let p2 = out
        .write_snapshot_atomic(1, FrameFormat::Jpeg, b"second-frame-longer")
        .await
        .unwrap();
    assert_eq!(p2, p);
    assert_eq!(std::fs::read(&p).unwrap(), b"second-frame-longer");
    assert_eq!(names(out.path()), vec!["frame-00000001.jpg"]);

    // PNG and RGB get their own extensions; no temp file ever remains.
    let png = out.write_snapshot_atomic(2, FrameFormat::Png, b"png").await.unwrap();
    let rgb = out.write_snapshot_atomic(3, FrameFormat::Rgb, b"rgb").await.unwrap();
    assert_eq!(std::fs::read(&png).unwrap(), b"png");
    assert_eq!(std::fs::read(&rgb).unwrap(), b"rgb");
    assert_eq!(
        names(out.path()),
        vec!["frame-00000001.jpg", "frame-00000002.png", "frame-00000003.rgb"]
    );
}

#[tokio::test]
async fn atomic_write_refuses_a_directory_target_and_leaves_no_partial_or_temp_files() {
    let tmp = TestDir::new("atomic-dir-target");
    let out = OutDir::new(&tmp.path).unwrap();
    let target = out.path().join("frame-00000001.jpg");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    let err = out
        .write_snapshot_atomic(1, FrameFormat::Jpeg, b"new-frame")
        .await
        .unwrap_err();
    assert_eq!(err.code(), "unsafe_out_path");
    // Existing directory and its content are preserved; no partial frame or temp dotfile.
    assert!(target.is_dir());
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
    let names: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["frame-00000001.jpg".to_string()]);
}

#[tokio::test]
async fn atomic_write_failure_when_directory_is_missing_leaves_nothing_and_recovers() {
    let tmp = TestDir::new("atomic-missing");
    let sub = tmp.path.join("gone");
    let out = OutDir::new(&sub).unwrap();
    std::fs::remove_dir_all(&sub).unwrap();
    let err = out
        .write_snapshot_atomic(1, FrameFormat::Jpeg, b"payload")
        .await
        .unwrap_err();
    assert_eq!(err.code(), "io_error");
    assert!(!sub.exists(), "failed write must not create a partial frame file or directory");
    std::fs::create_dir_all(&sub).unwrap();
    let ok = out
        .write_snapshot_atomic(1, FrameFormat::Jpeg, b"payload")
        .await
        .unwrap();
    assert_eq!(std::fs::read(&ok).unwrap(), b"payload");
    let names: Vec<String> = std::fs::read_dir(&sub)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["frame-00000001.jpg".to_string()]);
}

#[cfg(windows)]
#[tokio::test]
async fn atomic_write_replace_failure_on_windows_preserves_target_and_removes_temp() {
    let tmp = TestDir::new("atomic-ro");
    let out = OutDir::new(&tmp.path).unwrap();
    let final_path = out.path().join("frame-00000001.jpg");
    std::fs::write(&final_path, b"original").unwrap();
    let mut perms = std::fs::metadata(&final_path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&final_path, perms).unwrap();
    let res = out.write_snapshot_atomic(1, FrameFormat::Jpeg, b"replacement").await;
    // Restore permissions so TestDir cleanup can delete the directory.
    if let Ok(meta) = std::fs::metadata(&final_path) {
        let mut p = meta.permissions();
        p.set_readonly(false);
        let _ = std::fs::set_permissions(&final_path, p);
    }
    match res {
        Ok(path) => {
            // If this Windows configuration allows replacing a read-only target, the
            // final file is the complete new payload (never partial).
            assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        }
        Err(e) => {
            assert_eq!(e.code(), "io_error");
            // Original file is preserved intact on failure.
            assert_eq!(std::fs::read(&final_path).unwrap(), b"original");
        }
    }
    let leftovers: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temp leftovers after failure: {leftovers:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn atomic_write_failure_in_readonly_directory_leaves_no_partial_files() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = TestDir::new("atomic-ro-dir");
    let out = OutDir::new(&tmp.path).unwrap();
    let dir = out.path().to_path_buf();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let res = out.write_snapshot_atomic(1, FrameFormat::Jpeg, b"data").await;
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
    let err = res.unwrap_err();
    assert_eq!(err.code(), "io_error");
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert!(entries.is_empty(), "no partial files or temp siblings in read-only dir");
}
