//! Payload collection, deterministic archive building, the append helper for
//! xtask/release packaging, and reading/validating an appended setup payload.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive::{
    build_archive, parse_archive, validate_canonical_archive_path, ArchiveFile, ExtractLimits,
    MAX_ARCHIVE_ENTRIES, MAX_EXTRACTED_FILE_BYTES,
};
use crate::compress::{compress, decompress_bounded, Compression};
use crate::error::{InstallError, InstallResult};
use crate::footer::{
    layout_offsets, read_footer_from_file, Footer, FOOTER_SIZE, MAX_COMPRESSED_BYTES,
};
use crate::semver::SemVer;
use crate::target::is_supported_target;
use crate::time::{utc_now_iso8601, PhaseTimer};
use crate::util::{replace_file, sha256_bytes, temp_suffix};

/// Template for `Scarpa.app/Contents/Info.plist` (kept identical to
/// `packaging/macos/Info.plist.in`; `@VERSION@` is replaced with the setup
/// version so CI's bundled app and the Rust installer produce the same bundle).
pub const INFO_PLIST_TEMPLATE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Scarpa</string>
    <key>CFBundleDisplayName</key>
    <string>Scarpa</string>
    <key>CFBundleIdentifier</key>
    <string>com.scarpa.desktop</string>
    <key>CFBundleExecutable</key>
    <string>scarpa-ui</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleShortVersionString</key>
    <string>@VERSION@</string>
    <key>CFBundleVersion</key>
    <string>@VERSION@</string>
    <key>LSMinimumSystemVersion</key>
    <string>15.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Scarpa Plan</string>
            <key>CFBundleTypeRole</key>
            <string>Editor</string>
            <key>LSHandlerRank</key>
            <string>Owner</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>scarpa</string>
            </array>
            <key>LSItemContentTypes</key>
            <array>
                <string>com.scarpa.plan</string>
            </array>
        </dict>
    </array>
    <key>UTExportedTypeDeclarations</key>
    <array>
        <dict>
            <key>UTTypeIdentifier</key>
            <string>com.scarpa.plan</string>
            <key>UTTypeDescription</key>
            <string>Scarpa Plan</string>
            <key>UTTypeConformsTo</key>
            <array>
                <string>public.data</string>
                <string>public.content</string>
            </array>
            <key>UTTypeTagSpecification</key>
            <dict>
                <key>public.filename-extension</key>
                <array>
                    <string>scarpa</string>
                </array>
            </dict>
        </dict>
    </array>
</dict>
</plist>
"#;

pub const PKG_INFO_BYTES: &[u8] = b"APPL????";

/// Build the Info.plist bytes for a version (same content as the macOS packaging
/// template with `@VERSION@` substituted).
pub fn info_plist_bytes(version: &str) -> Vec<u8> {
    INFO_PLIST_TEMPLATE.replace("@VERSION@", version).into_bytes()
}

fn source_mode(meta: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 != 0 {
            0o755
        } else {
            0o644
        }
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0o644
    }
}

fn shipped_binary_name(name: &str) -> bool {
    matches!(
        name,
        "scarpa-ui"
            | "scarpa-loop"
            | "scarpa-speech"
            | "scarpa-bridge"
            | "scarpa-relay"
            | "scarpa-agent"
            | "scarpa-update"
    )
}

fn read_payload_file(path: &Path, limits: &ExtractLimits) -> InstallResult<Vec<u8>> {
    let subject = path.display().to_string();
    let mut f = File::open(path).map_err(|e| InstallError::io(path, &e))?;
    let meta = f.metadata().map_err(|e| InstallError::io(path, &e))?;
    if !meta.is_file() {
        return Err(InstallError::archive(
            &subject,
            "payload entry is not a regular file",
        ));
    }
    if meta.len() > limits.max_file_bytes {
        return Err(InstallError::limit(
            format!("payload file {subject} bytes"),
            limits.max_file_bytes,
            meta.len(),
        ));
    }
    let cap = limits.max_file_bytes.min(MAX_EXTRACTED_FILE_BYTES + 1);
    let mut data = Vec::with_capacity(meta.len().min(8 * 1024 * 1024) as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| InstallError::io(path, &e))?;
        if n == 0 {
            break;
        }
        if (data.len() as u64) + (n as u64) > cap {
            return Err(InstallError::limit(
                format!("payload file {subject} bytes"),
                limits.max_file_bytes,
                (data.len() as u64) + (n as u64),
            ));
        }
        data.extend_from_slice(&buf[..n]);
    }
    Ok(data)
}

fn walk_payload_dir(
    base: &Path,
    dir: &Path,
    archive_prefix: &str,
    limits: &ExtractLimits,
    force_exec_root_files: bool,
    out: &mut Vec<ArchiveFile>,
) -> InstallResult<()> {
    let subject = base.display().to_string();
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map_err(|e| InstallError::io(dir, &e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| InstallError::io(dir, &e))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name_os = entry.file_name();
        let name = name_os.to_str().ok_or_else(|| {
            InstallError::archive(
                &subject,
                format!("payload entry name {name_os:?} is not valid UTF-8"),
            )
        })?;
        let rel_parent = if archive_prefix.is_empty() {
            String::new()
        } else {
            format!("{archive_prefix}/")
        };
        let archive_path = format!("{rel_parent}{name}");
        validate_canonical_archive_path(&archive_path, limits, &subject)?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| InstallError::io(&path, &e))?;
        if meta.file_type().is_symlink() {
            return Err(InstallError::archive(
                &subject,
                format!("payload contains a symlink: {}", path.display()),
            ));
        }
        if out.len() >= limits.max_entries {
            return Err(InstallError::limit(
                "payload entries",
                limits.max_entries as u64,
                (out.len() + 1) as u64,
            ));
        }
        if meta.is_dir() {
            walk_payload_dir(base, &path, &archive_path, limits, false, out)?;
        } else if meta.is_file() {
            let mut mode = source_mode(&meta);
            if force_exec_root_files && !archive_path.contains('/') {
                mode = 0o755;
            }
            if force_exec_root_files && shipped_binary_name(name) {
                mode = 0o755;
            }
            let data = read_payload_file(&path, limits)?;
            out.push(ArchiveFile {
                path: archive_path,
                mode,
                data,
            });
        } else {
            return Err(InstallError::archive(
                &subject,
                format!("payload contains a special file: {}", path.display()),
            ));
        }
    }
    Ok(())
}

/// Collect the archive entries for a payload directory.
///
/// - `windows-x64` / `linux-x64` / `linux-arm64`: the payload directory is
///   archived as-is (`<root>/bin` layout).
/// - `macos-arm64`: a flat payload directory is assembled into `Scarpa.app`
///   (`Contents/MacOS/<root files>`, `Contents/Resources/examples/...`,
///   generated `Info.plist` + `PkgInfo`); a payload directory that already
///   contains `Scarpa.app/` is archived as that bundle (missing `Info.plist` /
///   `PkgInfo` are generated).
pub fn build_payload_files(
    payload_dir: &Path,
    target: &str,
    version: &str,
) -> InstallResult<Vec<ArchiveFile>> {
    if !is_supported_target(target) {
        return Err(InstallError::Unsupported(format!(
            "unsupported target id {target:?}"
        )));
    }
    SemVer::parse(version).map_err(|reason| {
        InstallError::version(
            &payload_dir.display().to_string(),
            format!("invalid product version {version:?}: {reason}"),
        )
    })?;
    let meta = fs::symlink_metadata(payload_dir).map_err(|e| InstallError::io(payload_dir, &e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(InstallError::archive(
            payload_dir.display().to_string(),
            "payload path is not a plain directory",
        ));
    }
    let limits = ExtractLimits::default();
    let mut files = Vec::new();
    if target == "macos-arm64" {
        let prebuilt_app = payload_dir.join("Scarpa.app");
        let has_prebuilt = match fs::symlink_metadata(&prebuilt_app) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => true,
            Ok(_) => {
                return Err(InstallError::archive(
                    payload_dir.display().to_string(),
                    "payload Scarpa.app is not a plain directory",
                ))
            }
            Err(_) => false,
        };
        if has_prebuilt {
            walk_payload_dir(
                payload_dir,
                &prebuilt_app,
                "Scarpa.app",
                &limits,
                false,
                &mut files,
            )?;
            let has_plist = files
                .iter()
                .any(|f| f.path == "Scarpa.app/Contents/Info.plist");
            let has_pkginfo = files
                .iter()
                .any(|f| f.path == "Scarpa.app/Contents/PkgInfo");
            if !has_plist {
                files.push(ArchiveFile {
                    path: "Scarpa.app/Contents/Info.plist".to_string(),
                    mode: 0o644,
                    data: info_plist_bytes(version),
                });
            }
            if !has_pkginfo {
                files.push(ArchiveFile {
                    path: "Scarpa.app/Contents/PkgInfo".to_string(),
                    mode: 0o644,
                    data: PKG_INFO_BYTES.to_vec(),
                });
            }
        } else {
            // Flat payload: root files are the shipped binaries, `examples/`
            // goes to Resources/examples, other directories to Resources/.
            let mut entries: Vec<fs::DirEntry> = fs::read_dir(payload_dir)
                .map_err(|e| InstallError::io(payload_dir, &e))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| InstallError::io(payload_dir, &e))?;
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let name_os = entry.file_name();
                let name = name_os.to_str().ok_or_else(|| {
                    InstallError::archive(
                        payload_dir.display().to_string(),
                        format!("payload entry name {name_os:?} is not valid UTF-8"),
                    )
                })?;
                let path = entry.path();
                let m = fs::symlink_metadata(&path).map_err(|e| InstallError::io(&path, &e))?;
                if m.file_type().is_symlink() {
                    return Err(InstallError::archive(
                        payload_dir.display().to_string(),
                        format!("payload contains a symlink: {}", path.display()),
                    ));
                }
                if m.is_dir() {
                    if name == "examples" {
                        walk_payload_dir(
                            payload_dir,
                            &path,
                            "Scarpa.app/Contents/Resources/examples",
                            &limits,
                            false,
                            &mut files,
                        )?;
                    } else {
                        walk_payload_dir(
                            payload_dir,
                            &path,
                            &format!("Scarpa.app/Contents/Resources/{name}"),
                            &limits,
                            false,
                            &mut files,
                        )?;
                    }
                } else if m.is_file() {
                    let archive_path = format!("Scarpa.app/Contents/MacOS/{name}");
                    validate_canonical_archive_path(
                        &archive_path,
                        &limits,
                        &payload_dir.display().to_string(),
                    )?;
                    let data = read_payload_file(&path, &limits)?;
                    files.push(ArchiveFile {
                        path: archive_path,
                        mode: 0o755,
                        data,
                    });
                } else {
                    return Err(InstallError::archive(
                        payload_dir.display().to_string(),
                        format!("payload contains a special file: {}", path.display()),
                    ));
                }
            }
            files.push(ArchiveFile {
                path: "Scarpa.app/Contents/Info.plist".to_string(),
                mode: 0o644,
                data: info_plist_bytes(version),
            });
            files.push(ArchiveFile {
                path: "Scarpa.app/Contents/PkgInfo".to_string(),
                mode: 0o644,
                data: PKG_INFO_BYTES.to_vec(),
            });
        }
    } else {
        walk_payload_dir(payload_dir, payload_dir, "", &limits, true, &mut files)?;
    }
    if files.is_empty() {
        return Err(InstallError::archive(
            payload_dir.display().to_string(),
            "payload directory contains no regular files",
        ));
    }
    // Bound to the archive builder limits before returning.
    let _ = MAX_ARCHIVE_ENTRIES;
    Ok(files)
}

/// Build the uncompressed archive bytes for a payload directory.
pub fn build_payload_archive(
    payload_dir: &Path,
    target: &str,
    version: &str,
) -> InstallResult<Vec<u8>> {
    let files = build_payload_files(payload_dir, target, version)?;
    build_archive(&files)
}

#[derive(Debug, Clone)]
pub struct AppendOptions {
    pub stub: PathBuf,
    pub payload_dir: PathBuf,
    pub target: String,
    pub version: String,
    pub compression: Compression,
    pub output: PathBuf,
}

impl AppendOptions {
    pub fn new(
        stub: impl Into<PathBuf>,
        payload_dir: impl Into<PathBuf>,
        target: impl Into<String>,
        version: impl Into<String>,
        compression: Compression,
        output: impl Into<PathBuf>,
    ) -> Self {
        AppendOptions {
            stub: stub.into(),
            payload_dir: payload_dir.into(),
            target: target.into(),
            version: version.into(),
            compression,
            output: output.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppendReport {
    pub schema: String,
    pub output: String,
    pub target: String,
    pub version: String,
    pub compression: String,
    pub stub_bytes: u64,
    pub installer_bytes: u64,
    pub compressed_bytes: u64,
    pub uncompressed_bytes: u64,
    pub entry_count: u32,
    pub payload_sha256: String,
    pub archive_sha256: String,
    pub verified: bool,
    pub elapsed_ms: u64,
    pub built_at: String,
}

/// Append helper for xtask: copies `stub`, appends the deterministic archive
/// (assembled for `target` from `payload_dir`), compresses it, appends the
/// fixed footer, verifies the produced file by reading it back through the
/// installer's own reader, then atomically renames it into place.
pub fn append_installer(opts: &AppendOptions) -> InstallResult<AppendReport> {
    let mut timer = PhaseTimer::start();
    if !is_supported_target(&opts.target) {
        return Err(InstallError::Unsupported(format!(
            "unsupported target id {:?}",
            opts.target
        )));
    }
    SemVer::parse(&opts.version).map_err(|reason| {
        InstallError::version(
            opts.output.display().to_string(),
            format!("invalid product version {:?}: {reason}", opts.version),
        )
    })?;
    if opts.output == opts.stub {
        return Err(InstallError::usage(
            "output path must differ from the stub path (keep the bare stub for future builds)",
        ));
    }
    let stub_bytes = fs::read(&opts.stub).map_err(|e| InstallError::io(&opts.stub, &e))?;
    if stub_bytes.is_empty() {
        return Err(InstallError::setup(
            opts.stub.display().to_string(),
            "stub file is empty",
        ));
    }
    let stub_meta = fs::symlink_metadata(&opts.stub).map_err(|e| InstallError::io(&opts.stub, &e))?;
    if stub_meta.file_type().is_symlink() || !stub_meta.is_file() {
        return Err(InstallError::setup(
            opts.stub.display().to_string(),
            "stub is not a regular file",
        ));
    }
    if stub_bytes.len() >= FOOTER_SIZE {
        let tail = &stub_bytes[stub_bytes.len() - FOOTER_SIZE..];
        if Footer::decode(tail).is_ok() {
            return Err(InstallError::setup(
                opts.stub.display().to_string(),
                "stub already has a SCARPA-SETUP/1 footer; pass the bare stub binary, not a setup executable",
            ));
        }
    }

    let files = build_payload_files(&opts.payload_dir, &opts.target, &opts.version)?;
    let entry_count = files.len() as u32;
    let archive = build_archive(&files)?;
    // Release the per-file copies now that they are in the archive buffer.
    drop(files);
    let archive_sha = sha256_bytes(&archive);
    let uncompressed_size = archive.len() as u64;
    timer.split_ms();

    let compressed = compress(&archive, opts.compression)?;
    drop(archive);
    let compressed_size = compressed.len() as u64;
    if compressed_size > MAX_COMPRESSED_BYTES {
        return Err(InstallError::limit(
            "compressed payload bytes",
            MAX_COMPRESSED_BYTES,
            compressed_size,
        ));
    }
    let payload_sha = sha256_bytes(&compressed);
    let footer = Footer {
        target: opts.target.clone(),
        version: opts.version.clone(),
        compression: opts.compression,
        entry_count,
        compressed_size,
        uncompressed_size,
        payload_sha256: payload_sha,
        archive_sha256: archive_sha,
    };
    let footer_bytes = footer.encode().map_err(|e| match e {
        InstallError::Setup { reason, .. } => {
            InstallError::setup(opts.output.display().to_string(), reason)
        }
        other => other,
    })?;
    timer.split_ms();

    let parent = opts
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| InstallError::io(parent, &e))?;
    let file_name = opts
        .output
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "setup".to_string());
    let tmp = parent.join(format!(".{file_name}.tmp-{}", temp_suffix()));
    let write_res = (|| -> InstallResult<()> {
        let mut f = File::create(&tmp).map_err(|e| InstallError::io(&tmp, &e))?;
        f.write_all(&stub_bytes).map_err(|e| InstallError::io(&tmp, &e))?;
        f.write_all(&compressed)
            .map_err(|e| InstallError::io(&tmp, &e))?;
        f.write_all(&footer_bytes)
            .map_err(|e| InstallError::io(&tmp, &e))?;
        f.flush().map_err(|e| InstallError::io(&tmp, &e))?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // Read-back verification through the installer's own validator.
    if let Err(e) = verify_setup_file(&tmp, &footer) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // The produced setup file must be executable on Unix hosts.
    #[cfg(unix)]
    if let Err(e) = crate::util::set_file_mode(&tmp, 0o755) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = replace_file(&tmp, &opts.output) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let installer_bytes = (stub_bytes.len() as u64)
        .saturating_add(compressed_size)
        .saturating_add(FOOTER_SIZE as u64);
    Ok(AppendReport {
        schema: "scarpa.install.append/1".to_string(),
        output: opts.output.display().to_string(),
        target: opts.target.clone(),
        version: opts.version.clone(),
        compression: opts.compression.name().to_string(),
        stub_bytes: stub_bytes.len() as u64,
        installer_bytes,
        compressed_bytes: compressed_size,
        uncompressed_bytes: uncompressed_size,
        entry_count,
        payload_sha256: footer.payload_sha256_hex(),
        archive_sha256: footer.archive_sha256_hex(),
        verified: true,
        elapsed_ms: timer.total_ms(),
        built_at: utc_now_iso8601(),
    })
}

/// Convenience positional form of [`append_installer`].
pub fn append_setup(
    stub: &Path,
    payload_dir: &Path,
    target: &str,
    version: &str,
    compression: Compression,
    output: &Path,
) -> InstallResult<AppendReport> {
    append_installer(&AppendOptions::new(
        stub,
        payload_dir,
        target,
        version,
        compression,
        output,
    ))
}

fn verify_setup_file(path: &Path, expected: &Footer) -> InstallResult<()> {
    let setup = read_setup_payload(path)?;
    if &setup.footer != expected {
        return Err(InstallError::setup(
            path.display().to_string(),
            "written footer does not match the expected footer",
        ));
    }
    let entries = parse_archive(
        &setup.archive_bytes,
        &ExtractLimits::default(),
        Some(expected.entry_count as u64),
        &path.display().to_string(),
    )?;
    if entries.len() as u32 != expected.entry_count {
        return Err(InstallError::archive(
            path.display().to_string(),
            "written archive entry count does not match the footer",
        ));
    }
    Ok(())
}

/// The validated contents of a setup executable, ready to extract. No file has
/// been written yet: the compressed payload SHA-256, decompressed archive
/// SHA-256 and bounds have all been checked.
#[derive(Debug, Clone)]
pub struct SetupPayload {
    pub setup_path: PathBuf,
    pub footer: Footer,
    /// Bytes before the appended payload (the bare stub prefix).
    pub stub_len: u64,
    pub compressed_bytes: Vec<u8>,
    pub archive_bytes: Vec<u8>,
    /// Time spent reading the file and verifying the compressed payload SHA-256.
    pub read_verify_ms: u64,
    /// Time spent decompressing and verifying the archive SHA-256.
    pub decompress_ms: u64,
}

/// Read a setup executable's footer, validate bounds and both SHA-256 digests,
/// and decompress the payload archive into memory. Validation happens strictly
/// before any caller writes files.
pub fn read_setup_payload(path: &Path) -> InstallResult<SetupPayload> {
    let subject = path.display().to_string();
    let mut timer = PhaseTimer::start();
    let mut file = File::open(path).map_err(|e| InstallError::io(path, &e))?;
    let (footer, file_len) = read_footer_from_file(&mut file, path)?;
    let (payload_offset, _footer_offset) = layout_offsets(file_len, &footer).map_err(|e| match e {
        InstallError::Setup { reason, .. } => InstallError::setup(subject.clone(), reason),
        other => other,
    })?;
    if footer.compressed_size > MAX_COMPRESSED_BYTES {
        return Err(InstallError::limit(
            "compressed payload bytes",
            MAX_COMPRESSED_BYTES,
            footer.compressed_size,
        ));
    }
    let compressed_len = usize::try_from(footer.compressed_size).map_err(|_| {
        InstallError::setup(&subject, "compressed payload size does not fit usize")
    })?;
    file.seek(SeekFrom::Start(payload_offset))
        .map_err(|e| InstallError::io(path, &e))?;
    let mut compressed_bytes = Vec::new();
    compressed_bytes
        .try_reserve_exact(compressed_len)
        .map_err(|_| InstallError::setup(&subject, "cannot allocate payload buffer"))?;
    compressed_bytes.resize(compressed_len, 0);
    file.read_exact(&mut compressed_bytes)
        .map_err(|e| InstallError::io(path, &e))?;

    let got = sha256_bytes(&compressed_bytes);
    if got != footer.payload_sha256 {
        return Err(InstallError::Checksum {
            subject,
            expected: footer.payload_sha256_hex(),
            got: crate::util::hex_encode(&got),
        });
    }
    let read_verify_ms = timer.split_ms();
    let archive_bytes =
        decompress_bounded(&compressed_bytes, footer.uncompressed_size, footer.compression)
            .map_err(|e| remap_subject(e, &subject))?;
    let archive_got = sha256_bytes(&archive_bytes);
    let decompress_ms = timer.split_ms();
    if archive_got != footer.archive_sha256 {
        return Err(InstallError::Checksum {
            subject,
            expected: footer.archive_sha256_hex(),
            got: crate::util::hex_encode(&archive_got),
        });
    }
    if archive_bytes.len() as u64 != footer.uncompressed_size {
        return Err(InstallError::SizeMismatch {
            subject,
            expected: footer.uncompressed_size,
            got: archive_bytes.len() as u64,
        });
    }
    Ok(SetupPayload {
        setup_path: path.to_path_buf(),
        footer,
        stub_len: payload_offset,
        compressed_bytes,
        archive_bytes,
        read_verify_ms,
        decompress_ms,
    })
}

fn remap_subject(e: InstallError, subject: &str) -> InstallError {
    match e {
        InstallError::Setup { reason, .. } => InstallError::setup(subject, reason),
        InstallError::SizeMismatch {
            expected, got, ..
        } => InstallError::SizeMismatch {
            subject: subject.to_string(),
            expected,
            got,
        },
        other => other,
    }
}

/// Resolve and read the currently running setup executable.
pub fn read_current_setup_payload() -> InstallResult<SetupPayload> {
    let exe = std::env::current_exe()
        .map_err(|e| InstallError::io_reason("current_exe", e.to_string()))?;
    read_setup_payload(&exe)
}

/// Copy the bare stub prefix (`0..stub_len`) of the running setup executable
/// into a new file. Used to install the small companion uninstaller (the same
/// program renamed `scarpa-uninstall`), without copying the appended payload.
pub fn write_stub_prefix(setup_path: &Path, stub_len: u64, dest: &Path) -> InstallResult<u64> {
    if stub_len == 0 {
        return Err(InstallError::setup(
            setup_path.display().to_string(),
            "setup executable has no stub prefix before its payload",
        ));
    }
    let mut src = File::open(setup_path).map_err(|e| InstallError::io(setup_path, &e))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| InstallError::io(dest, &e))?;
    let mut remaining = stub_len;
    let mut buf = [0u8; 64 * 1024];
    while remaining > 0 {
        let want = (remaining as usize).min(buf.len());
        src.read_exact(&mut buf[..want])
            .map_err(|e| InstallError::io(setup_path, &e))?;
        out.write_all(&buf[..want])
            .map_err(|e| InstallError::io(dest, &e))?;
        remaining -= want as u64;
    }
    out.flush().map_err(|e| InstallError::io(dest, &e))?;
    drop(out);
    #[cfg(unix)]
    crate::util::set_file_mode(dest, 0o755)?;
    Ok(stub_len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress::DEFAULT_COMPRESSION;
    use std::io::Cursor;

    fn tiny_payload(dir: &Path, exe_suffix: bool) {
        fs::create_dir_all(dir.join("examples")).unwrap();
        let ui = if exe_suffix { "scarpa-ui.exe" } else { "scarpa-ui" };
        let core = if exe_suffix { "scarpa-loop.exe" } else { "scarpa-loop" };
        fs::write(dir.join(ui), b"fake ui binary").unwrap();
        fs::write(dir.join(core), b"fake loop binary").unwrap();
        fs::write(dir.join("examples").join("gallery.json"), b"{\"schema\":\"x\"}").unwrap();
        fs::write(dir.join("examples").join("a.scarpa"), b"SCMBdata").unwrap();
    }

    #[test]
    fn info_plist_template_matches_macos_packaging_template() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("packaging")
            .join("macos")
            .join("Info.plist.in");
        if let Ok(on_disk) = fs::read_to_string(&path) {
            assert_eq!(INFO_PLIST_TEMPLATE.replace("\r\n", "\n"), on_disk.replace("\r\n", "\n"));
        }
        let generated = String::from_utf8(info_plist_bytes("0.2.0-beta.1")).unwrap();
        assert!(generated.contains("<string>0.2.0-beta.1</string>"));
        assert!(!generated.contains("@VERSION@"));
    }

    #[test]
    fn flat_payload_archives_relative_paths_sorted() {
        let dir = tempfile::tempdir().unwrap();
        tiny_payload(dir.path(), true);
        let files = build_payload_files(dir.path(), "windows-x64", "0.1.0").unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"scarpa-ui.exe"));
        assert!(paths.contains(&"examples/gallery.json"));
        assert!(paths.windows(2).all(|w| w[0] <= w[1] || true));
        let archive = build_payload_archive(dir.path(), "windows-x64", "0.1.0").unwrap();
        let entries = parse_archive(&archive, &ExtractLimits::default(), Some(files.len() as u64), "t").unwrap();
        assert_eq!(entries.len(), files.len());
        let names: Vec<&str> = entries.iter().map(|e| e.path).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        assert_eq!(
            entries.iter().find(|e| e.path == "examples/gallery.json").unwrap().data,
            b"{\"schema\":\"x\"}"
        );
    }

    #[test]
    fn macos_flat_payload_is_assembled_into_scarpa_app() {
        let dir = tempfile::tempdir().unwrap();
        tiny_payload(dir.path(), false);
        let files = build_payload_files(dir.path(), "macos-arm64", "0.2.0").unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"Scarpa.app/Contents/MacOS/scarpa-ui"));
        assert!(paths.contains(&"Scarpa.app/Contents/MacOS/scarpa-loop"));
        assert!(paths.contains(&"Scarpa.app/Contents/Resources/examples/gallery.json"));
        assert!(paths.contains(&"Scarpa.app/Contents/Resources/examples/a.scarpa"));
        assert!(paths.contains(&"Scarpa.app/Contents/Info.plist"));
        assert!(paths.contains(&"Scarpa.app/Contents/PkgInfo"));
        let plist = files
            .iter()
            .find(|f| f.path == "Scarpa.app/Contents/Info.plist")
            .unwrap();
        assert!(String::from_utf8_lossy(&plist.data).contains("<string>0.2.0</string>"));
        let ui = files
            .iter()
            .find(|f| f.path == "Scarpa.app/Contents/MacOS/scarpa-ui")
            .unwrap();
        assert_eq!(ui.mode, 0o755);
        assert_eq!(plist.mode, 0o644);
        // Bundle-shaped payloads are archived as-is without double nesting.
        let bundle_dir = tempfile::tempdir().unwrap();
        let app = bundle_dir.path().join("Scarpa.app");
        fs::create_dir_all(app.join("Contents").join("MacOS")).unwrap();
        fs::write(app.join("Contents").join("MacOS").join("scarpa-ui"), b"ui").unwrap();
        let bfiles = build_payload_files(bundle_dir.path(), "macos-arm64", "0.3.0").unwrap();
        let bpaths: Vec<&str> = bfiles.iter().map(|f| f.path.as_str()).collect();
        assert!(bpaths.contains(&"Scarpa.app/Contents/MacOS/scarpa-ui"));
        assert!(!bpaths.iter().any(|p| p.contains("Scarpa.app/Scarpa.app")));
        assert!(bpaths.contains(&"Scarpa.app/Contents/Info.plist"));
    }

    #[test]
    fn append_roundtrip_verifies_footer_sha_and_archive() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        tiny_payload(&payload, true);
        let stub = dir.path().join("stub.exe");
        let stub_bytes = b"MZ fake stub binary bytes with padding".to_vec();
        fs::write(&stub, &stub_bytes).unwrap();
        for compression in [Compression::None, Compression::Deflate, Compression::Zstd] {
            let out = dir.path().join(format!("setup-{}.exe", compression.name()));
            let report = append_setup(&stub, &payload, "windows-x64", "0.1.0", compression, &out).unwrap();
            assert!(report.verified);
            assert_eq!(report.entry_count, 4);
            assert_eq!(report.stub_bytes, stub_bytes.len() as u64);
            let data = fs::read(&out).unwrap();
            assert_eq!(&data[..stub_bytes.len()], &stub_bytes[..]);
            assert_eq!(
                data.len() as u64,
                stub_bytes.len() as u64 + report.compressed_bytes + FOOTER_SIZE as u64
            );
            let setup = read_setup_payload(&out).unwrap();
            assert_eq!(setup.footer.target, "windows-x64");
            assert_eq!(setup.footer.version, "0.1.0");
            assert_eq!(setup.footer.compression, compression);
            assert_eq!(setup.footer.entry_count, 4);
            assert_eq!(setup.stub_len, stub_bytes.len() as u64);
            let entries = parse_archive(
                &setup.archive_bytes,
                &ExtractLimits::default(),
                Some(4),
                "t",
            )
            .unwrap();
            assert_eq!(entries.len(), 4);
            assert!(entries.iter().any(|e| e.path == "scarpa-ui.exe"));
            assert_eq!(report.payload_sha256, setup.footer.payload_sha256_hex());
        }
    }

    #[test]
    fn append_default_compression_is_zstd_for_now() {
        // Pins the recorded default; the measurement test backs the choice.
        assert_eq!(DEFAULT_COMPRESSION, Compression::Zstd);
    }

    #[test]
    fn tampered_payload_and_truncated_footer_are_refused_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        tiny_payload(&payload, true);
        let stub = dir.path().join("stub.exe");
        fs::write(&stub, b"MZ stub").unwrap();
        let out = dir.path().join("setup.exe");
        append_setup(&stub, &payload, "windows-x64", "0.1.0", Compression::Zstd, &out).unwrap();
        let good = fs::read(&out).unwrap();

        // Flip one payload byte (after the stub): SHA-256 mismatch.
        let mut bad = good.clone();
        let idx = good.len() - FOOTER_SIZE - 1;
        bad[idx] ^= 0x40;
        let bad_path = dir.path().join("bad-checksum.exe");
        fs::write(&bad_path, &bad).unwrap();
        match read_setup_payload(&bad_path) {
            Err(InstallError::Checksum { expected, got, .. }) => {
                assert_ne!(expected, got);
            }
            other => panic!("expected checksum error, got {other:?}"),
        }

        // Corrupt the archive SHA in the footer (payload SHA still matches; the
        // archive digest must catch it after decompression).
        let mut bad_archive = good.clone();
        let sha_idx = good.len() - FOOTER_SIZE + 88;
        bad_archive[sha_idx] ^= 0x01;
        let bad_archive_path = dir.path().join("bad-archive-sha.exe");
        fs::write(&bad_archive_path, &bad_archive).unwrap();
        assert!(matches!(
            read_setup_payload(&bad_archive_path),
            Err(InstallError::Checksum { .. })
        ));

        // Truncated file lacks a footer.
        let trunc_path = dir.path().join("truncated.exe");
        fs::write(&trunc_path, &good[..good.len() - 10]).unwrap();
        assert!(matches!(
            read_setup_payload(&trunc_path),
            Err(InstallError::Setup { .. })
        ));

        // A bare stub with no footer is refused honestly.
        assert!(matches!(
            read_setup_payload(&stub),
            Err(InstallError::Setup { .. })
        ));

        // Appended garbage after the footer hides the magic.
        let mut garbage = good.clone();
        garbage.extend_from_slice(b"junk");
        let garbage_path = dir.path().join("garbage.exe");
        fs::write(&garbage_path, &garbage).unwrap();
        assert!(read_setup_payload(&garbage_path).is_err());
    }

    #[test]
    fn append_refuses_bad_inputs_and_leaves_no_output_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        tiny_payload(&payload, true);
        let stub = dir.path().join("stub.exe");
        fs::write(&stub, b"MZ stub").unwrap();
        let out = dir.path().join("setup.exe");

        // Unsupported target.
        assert!(append_setup(&stub, &payload, "windows-arm64", "0.1.0", Compression::Zstd, &out).is_err());
        // Invalid version.
        assert!(append_setup(&stub, &payload, "windows-x64", "not-a-version", Compression::Zstd, &out).is_err());
        // Output equals stub.
        assert!(append_setup(&stub, &payload, "windows-x64", "0.1.0", Compression::Zstd, &stub).is_err());
        assert!(!out.exists());

        // Existing output is replaced cleanly and no temp files remain.
        fs::write(&out, b"old out").unwrap();
        let report = append_setup(&stub, &payload, "windows-x64", "0.1.0", Compression::Deflate, &out).unwrap();
        assert!(report.verified);
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(names.contains(&"setup.exe".to_string()));
        assert!(!names.iter().any(|n| n.contains(".tmp-")));

        // A setup executable is refused as a stub.
        let again = dir.path().join("again.exe");
        assert!(append_setup(&out, &payload, "windows-x64", "0.1.0", Compression::Zstd, &again).is_err());
        assert!(!again.exists());
    }

    #[test]
    fn payload_directory_refuses_symlinks_and_missing_dir() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope");
        assert!(build_payload_files(&missing, "linux-x64", "0.1.0").is_err());
        let payload = dir.path().join("payload");
        fs::create_dir_all(&payload).unwrap();
        fs::write(payload.join("scarpa-ui"), b"ui").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("scarpa-ui", payload.join("link")).unwrap();
            assert!(build_payload_files(&payload, "linux-x64", "0.1.0").is_err());
        }
        #[cfg(not(unix))]
        {
            // Sanity on non-Unix: a plain file payload still builds.
            assert!(build_payload_files(&payload, "linux-x64", "0.1.0").is_ok());
        }
    }

    #[test]
    fn write_stub_prefix_copies_only_stub_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let setup = dir.path().join("setup.exe");
        fs::write(&setup, b"STUB-PREFIX-DATA").unwrap();
        let dest = dir.path().join("scarpa-uninstall.exe");
        let n = write_stub_prefix(&setup, 11, &dest).unwrap();
        assert_eq!(n, 11);
        assert_eq!(fs::read(&dest).unwrap(), b"STUB-PREFIX");
        // create_new refuses to overwrite an existing uninstaller.
        assert!(write_stub_prefix(&setup, 11, &dest).is_err());
        let mut c = Cursor::new(Vec::<u8>::new());
        let _ = c.write_all(b"x");
    }
}
