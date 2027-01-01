mod common;

use std::fs;
use std::path::Path;

use common::{make_tar_gz, make_zip, TarSpec, ZipSpec};
use scarpa_update::archive::{
    archive_kind_for_target, copy_payload_tree, extract_archive, extract_archive_with_limits,
    safe_relative_path, validate_payload_layout, ArchiveKind, ExtractLimits,
};
use scarpa_update::error::UpdateError;

fn write_bytes(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn safe_relative_path_rules() {
    let limits = ExtractLimits::default();
    assert_eq!(
        safe_relative_path("bin/scarpa-ui.exe", &limits, "a").unwrap(),
        Some(std::path::PathBuf::from("bin").join("scarpa-ui.exe"))
    );
    assert_eq!(safe_relative_path("./a/./b.txt", &limits, "a").unwrap(), Some(std::path::PathBuf::from("a").join("b.txt")));
    assert_eq!(safe_relative_path(".", &limits, "a").unwrap(), None);
    for bad in [
        "/etc/passwd",
        "\\windows\\system32\\x",
        "../evil.txt",
        "a/../../evil.txt",
        "a\\..\\evil.txt",
        "C:/evil.txt",
        "C:evil.txt",
        "a/b:stream",
        "a/CON",
        "a/NUL.txt",
        "a/trailing.",
        "a/trailing ",
        "a/\0b",
    ] {
        assert!(
            safe_relative_path(bad, &limits, "a").is_err(),
            "expected {bad:?} refused"
        );
    }
    let tiny = ExtractLimits {
        max_path_components: 2,
        max_path_chars: 10,
        ..ExtractLimits::default()
    };
    assert!(safe_relative_path("a/b/c", &tiny, "a").is_err());
    assert!(safe_relative_path("abcdefghijk", &tiny, "a").is_err());
}

#[test]
fn zip_and_tar_extract_valid_archives() {
    let dir = tempfile::tempdir().unwrap();
    let zip = make_zip(&[
        ZipSpec::file("scarf-ui.exe", b"ui"),
        ZipSpec::file("core/readme.txt", b"hello"),
        ZipSpec::dir("empty/"),
    ]);
    let zp = write_bytes(dir.path(), "a.zip", &zip);
    let dest = dir.path().join("out-zip");
    fs::create_dir(&dest).unwrap();
    let rep = extract_archive(ArchiveKind::Zip, &zp, &dest).unwrap();
    assert_eq!(rep.files, 2);
    assert!(rep.dirs >= 1);
    assert_eq!(rep.bytes, 7);
    assert_eq!(fs::read(dest.join("scarf-ui.exe")).unwrap(), b"ui");
    assert_eq!(fs::read(dest.join("core/readme.txt")).unwrap(), b"hello");
    validate_payload_layout("windows-x64", &dest).unwrap();
    assert!(validate_payload_layout("macos-arm64", &dest).is_err());

    let tar = make_tar_gz(&[
        TarSpec::dir("Scarpa.app/"),
        TarSpec::dir("Scarpa.app/Contents/"),
        TarSpec::file("Scarpa.app/Contents/MacOS/scarpa-ui", b"ui-mac"),
    ]);
    let tp = write_bytes(dir.path(), "a.tar.gz", &tar);
    let dest2 = dir.path().join("out-tar");
    fs::create_dir(&dest2).unwrap();
    let rep = extract_archive(ArchiveKind::TarGz, &tp, &dest2).unwrap();
    assert_eq!(rep.files, 1);
    assert_eq!(fs::read(dest2.join("Scarpa.app/Contents/MacOS/scarpa-ui")).unwrap(), b"ui-mac");
    validate_payload_layout("macos-arm64", &dest2).unwrap();

    // Missing Scarpa.app for mac target.
    let bad_layout = dir.path().join("bad-layout");
    fs::create_dir(&bad_layout).unwrap();
    fs::write(bad_layout.join("scarpa-ui"), b"x").unwrap();
    assert!(validate_payload_layout("macos-arm64", &bad_layout).is_err());
    // No regular files.
    let empty = dir.path().join("empty-dest");
    fs::create_dir(&empty).unwrap();
    assert!(validate_payload_layout("linux-x64", &empty).is_err());

    // linux-arm64 uses the tar.gz flat-bin layout (same as linux-x64).
    assert_eq!(archive_kind_for_target("linux-arm64").unwrap(), ArchiveKind::TarGz);
    assert_eq!(archive_kind_for_target("linux-x64").unwrap(), ArchiveKind::TarGz);
    assert_eq!(archive_kind_for_target("windows-x64").unwrap(), ArchiveKind::Zip);
    assert_eq!(archive_kind_for_target("macos-arm64").unwrap(), ArchiveKind::TarGz);
    assert!(archive_kind_for_target("windows-arm64").is_err());
    let arm = make_tar_gz(&[
        TarSpec::file("scarpa-ui", b"arm-ui"),
        TarSpec::file("scarpa-core", b"arm-core"),
    ]);
    let ap = write_bytes(dir.path(), "arm64.tar.gz", &arm);
    let dest_arm = dir.path().join("out-arm64");
    fs::create_dir(&dest_arm).unwrap();
    extract_archive(ArchiveKind::TarGz, &ap, &dest_arm).unwrap();
    validate_payload_layout("linux-arm64", &dest_arm).unwrap();
    assert!(validate_payload_layout("linux-arm64", &empty).is_err());
    // A flat regular file satisfies linux-arm64 even without Scarpa.app.
    validate_payload_layout("linux-arm64", &bad_layout).unwrap();
}

#[test]
fn zip_refuses_traversal_absolute_symlink_duplicates_and_limits() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("evil.txt");
    for (label, specs, expected_kind) in [
        (
            "dotdot",
            vec![ZipSpec::file("../evil.txt", b"bad")],
            "archive",
        ),
        (
            "backslash-dotdot",
            vec![ZipSpec::file("..\\evil.txt", b"bad")],
            "archive",
        ),
        ("absolute", vec![ZipSpec::file("/evil.txt", b"bad")], "archive"),
        ("drive", vec![ZipSpec::file("C:/evil.txt", b"bad")], "archive"),
        (
            "symlink",
            vec![ZipSpec::symlink("link", "/etc/passwd")],
            "archive",
        ),
    ] {
        let archive = make_zip(&specs);
        let zp = write_bytes(dir.path(), &format!("{label}.zip"), &archive);
        let dest = dir.path().join(format!("out-{label}"));
        fs::create_dir(&dest).unwrap();
        let err = extract_archive(ArchiveKind::Zip, &zp, &dest).unwrap_err();
        assert_eq!(err.kind(), expected_kind, "{label}: {err:?}");
        assert!(!outside.exists(), "{label} escaped dest");
        assert!(!dir.path().join("evil.txt").exists());
    }
    // Entry count limit.
    let many = make_zip(&[
        ZipSpec::file("a", b"1"),
        ZipSpec::file("b", b"2"),
        ZipSpec::file("c", b"3"),
    ]);
    let zp = write_bytes(dir.path(), "many.zip", &many);
    let dest = dir.path().join("out-many");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_entries: 2,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::Zip, &zp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    // Per-file byte limit.
    let one = make_zip(&[ZipSpec::file("big.txt", b"0123456789")]);
    let zp = write_bytes(dir.path(), "one.zip", &one);
    let dest = dir.path().join("out-one");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_file_bytes: 4,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::Zip, &zp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    // Total byte limit across files.
    let two = make_zip(&[
        ZipSpec::file("a.txt", b"123456"),
        ZipSpec::file("b.txt", b"123456"),
    ]);
    let zp = write_bytes(dir.path(), "two.zip", &two);
    let dest = dir.path().join("out-two");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_total_bytes: 10,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::Zip, &zp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    assert!(!dest.join("b.txt").exists() || fs::metadata(dest.join("b.txt")).unwrap().len() == 0);
}

#[test]
fn tar_refuses_traversal_absolute_symlink_hardlink_duplicates_and_limits() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("evil.txt");
    for (label, specs, expected_kind) in [
        (
            "dotdot",
            vec![TarSpec::file("../evil.txt", b"bad")],
            "archive",
        ),
        (
            "backslash-dotdot",
            vec![TarSpec::file("..\\evil.txt", b"bad")],
            "archive",
        ),
        ("absolute", vec![TarSpec::file("/evil.txt", b"bad")], "archive"),
        ("drive", vec![TarSpec::file("C:/evil.txt", b"bad")], "archive"),
        (
            "symlink",
            vec![TarSpec::symlink("link", "target")],
            "archive",
        ),
        (
            "hardlink",
            vec![TarSpec::hardlink("hard", "target")],
            "archive",
        ),
        (
            "duplicate",
            vec![
                TarSpec::file("same.txt", b"one"),
                TarSpec::file("same.txt", b"two"),
            ],
            "archive",
        ),
    ] {
        let archive = make_tar_gz(&specs);
        let tp = write_bytes(dir.path(), &format!("{label}.tar.gz"), &archive);
        let dest = dir.path().join(format!("out-{label}"));
        fs::create_dir(&dest).unwrap();
        let err = extract_archive(ArchiveKind::TarGz, &tp, &dest).unwrap_err();
        let kind = err.kind();
        assert_eq!(kind, expected_kind, "{label}: {err:?}");
        assert!(!outside.exists(), "{label} escaped dest");
    }
    let many = make_tar_gz(&[
        TarSpec::file("a", b"1"),
        TarSpec::file("b", b"2"),
        TarSpec::file("c", b"3"),
    ]);
    let tp = write_bytes(dir.path(), "many.tar.gz", &many);
    let dest = dir.path().join("out-many-tar");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_entries: 2,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::TarGz, &tp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    let one = make_tar_gz(&[TarSpec::file("big.txt", b"0123456789")]);
    let tp = write_bytes(dir.path(), "one.tar.gz", &one);
    let dest = dir.path().join("out-one-tar");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_file_bytes: 4,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::TarGz, &tp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    let two = make_tar_gz(&[
        TarSpec::file("a.txt", b"123456"),
        TarSpec::file("b.txt", b"123456"),
    ]);
    let tp = write_bytes(dir.path(), "two.tar.gz", &two);
    let dest = dir.path().join("out-two-tar");
    fs::create_dir(&dest).unwrap();
    let limits = ExtractLimits {
        max_total_bytes: 10,
        ..ExtractLimits::default()
    };
    let err = extract_archive_with_limits(ArchiveKind::TarGz, &tp, &dest, &limits).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
    assert!(!dest.join("b.txt").exists());
}

#[test]
fn invalid_archive_bytes_are_typed() {
    let dir = tempfile::tempdir().unwrap();
    let bad = write_bytes(dir.path(), "bad.zip", b"not a zip");
    let dest = dir.path().join("d1");
    fs::create_dir(&dest).unwrap();
    let err = extract_archive(ArchiveKind::Zip, &bad, &dest).unwrap_err();
    assert_eq!(err.kind(), "archive");
    let bad = write_bytes(dir.path(), "bad.tar.gz", b"not gzip");
    let dest = dir.path().join("d2");
    fs::create_dir(&dest).unwrap();
    let err = extract_archive(ArchiveKind::TarGz, &bad, &dest).unwrap_err();
    assert_eq!(err.kind(), "archive");
}

#[test]
fn copy_payload_tree_copies_and_refuses_existing_dest() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("a.txt"), b"aaa").unwrap();
    fs::write(src.join("sub/b.txt"), b"bb").unwrap();
    let dst = dir.path().join("dst");
    let rep = copy_payload_tree(&src, &dst).unwrap();
    assert_eq!(rep.files, 2);
    assert_eq!(rep.bytes, 5);
    assert_eq!(fs::read(dst.join("sub/b.txt")).unwrap(), b"bb");
    assert!(copy_payload_tree(&src, &dst).is_err());
}
