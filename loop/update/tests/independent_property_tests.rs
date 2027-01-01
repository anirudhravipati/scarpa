//! Seeded bounded property tests for `scarpa-update` (deterministic PRNG, no external
//! property-test dependency). Independent of the unit/contract suites.

use std::cmp::Ordering;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use sha2::Digest as _;

use scarpa_update::archive::{extract_archive, safe_relative_path, ArchiveKind, ExtractLimits};
use scarpa_update::error::UpdateError;
use scarpa_update::manifest::{parse_manifest, MANIFEST_SCHEMA, MAX_ARTIFACT_BYTES};
use scarpa_update::semver::{compare_versions, SemVer};
use scarpa_update::sign::{
    generate_keypair, hex_encode, sign_bytes, verify_signature,
};

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------------
// SemVer: generated versions vs an independent reference precedence comparator
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum RefPre {
    Num(u64),
    Text(String),
}

#[derive(Clone)]
struct RefVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<RefPre>,
    build: Option<String>,
}

impl RefVer {
    fn text(&self) -> String {
        let mut s = format!("{}.{}.{}", self.major, self.minor, self.patch);
        if !self.pre.is_empty() {
            s.push('-');
            for (i, p) in self.pre.iter().enumerate() {
                if i > 0 {
                    s.push('.');
                }
                match p {
                    RefPre::Num(n) => s.push_str(&n.to_string()),
                    RefPre::Text(t) => s.push_str(t),
                }
            }
        }
        if let Some(b) = &self.build {
            s.push('+');
            s.push_str(b);
        }
        s
    }

    fn cmp_ref(&self, other: &RefVer) -> Ordering {
        let core = (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                    let ord = match (a, b) {
                        (RefPre::Num(x), RefPre::Num(y)) => x.cmp(y),
                        (RefPre::Num(_), RefPre::Text(_)) => Ordering::Less,
                        (RefPre::Text(_), RefPre::Num(_)) => Ordering::Greater,
                        (RefPre::Text(x), RefPre::Text(y)) => x.as_bytes().cmp(y.as_bytes()),
                    };
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        }
    }
}

fn gen_version(rng: &mut Rng) -> RefVer {
    let pre_len = rng.below(4) as usize;
    let texts = ["alpha", "beta", "rc", "a", "B", "x1", "0A", "final"];
    let mut pre = Vec::new();
    for _ in 0..pre_len {
        if rng.below(2) == 0 {
            pre.push(RefPre::Num(rng.below(25)));
        } else {
            pre.push(RefPre::Text(rng.pick(&texts).to_string()));
        }
    }
    let build = if rng.below(3) == 0 {
        Some(rng.pick(&["build", "b.1", "001", "exp.sha.5114f85"]).to_string())
    } else {
        None
    };
    RefVer {
        major: rng.below(31),
        minor: rng.below(31),
        patch: rng.below(31),
        pre,
        build,
    }
}

#[test]
fn property_semver_matches_reference_total_order_and_roundtrips() {
    let mut rng = Rng::new(0x5eed_0001);
    let mut versions: Vec<(RefVer, SemVer, String)> = Vec::new();
    for _ in 0..120 {
        let rv = gen_version(&mut rng);
        let text = rv.text();
        let parsed = SemVer::parse(&text)
            .unwrap_or_else(|e| panic!("generated version {text:?} rejected: {e:?}"));
        assert_eq!(parsed.to_string(), text, "display roundtrip");
        let reparsed = SemVer::parse(&parsed.to_string()).unwrap();
        assert_eq!(parsed, reparsed);
        if rv.build.is_some() {
            // Build metadata never affects precedence: compare against the same version
            // with build metadata stripped.
            let base_text = text.split('+').next().unwrap();
            assert_eq!(
                compare_versions(&text, base_text).unwrap(),
                Ordering::Equal,
                "{text} vs {base_text}"
            );
        }
        versions.push((rv, parsed, text));
    }
    for i in 0..versions.len() {
        for j in 0..versions.len() {
            let (ra, _, ta) = &versions[i];
            let (rb, _, tb) = &versions[j];
            let want = ra.cmp_ref(rb);
            let got = compare_versions(ta, tb).unwrap();
            assert_eq!(got, want, "{ta} vs {tb}");
            let rev = compare_versions(tb, ta).unwrap();
            assert_eq!(got.reverse(), rev, "antisymmetry for {ta} vs {tb}");
        }
    }
    // Sampled transitivity triples.
    for _ in 0..500 {
        let a = &versions[rng.below(versions.len() as u64) as usize];
        let b = &versions[rng.below(versions.len() as u64) as usize];
        let c = &versions[rng.below(versions.len() as u64) as usize];
        let ab = compare_versions(&a.2, &b.2).unwrap();
        let bc = compare_versions(&b.2, &c.2).unwrap();
        let ac = compare_versions(&a.2, &c.2).unwrap();
        if ab == Ordering::Less && bc == Ordering::Less {
            assert_eq!(ac, Ordering::Less, "{} < {} < {}", a.2, b.2, c.2);
        }
        if ab == Ordering::Equal && bc == Ordering::Equal {
            assert_eq!(ac, Ordering::Equal);
        }
    }
}

// ---------------------------------------------------------------------------
// safe_relative_path: generated adversarial paths never escape a destination
// ---------------------------------------------------------------------------

#[test]
fn property_safe_relative_path_never_escapes_and_is_typed() {
    let limits = ExtractLimits::default();
    let components = [
        "a", "b", "dir", "file.txt", "CON", "nul.txt", "aux", "x:y", "bad.", "bad ", "..", ".",
        "", "x y", "é", "C:", "/", "\\", "long-name-with-dashes",
    ];
    let seps = ["/", "\\", "//", "/./", "\\.\\"];
    let mut rng = Rng::new(0x5eed_0002);
    let mut ok_paths = 0usize;
    let mut refused = 0usize;
    for _ in 0..2000 {
        let n = rng.below(6) as usize;
        let mut raw = String::new();
        if rng.below(8) == 0 {
            raw.push_str(rng.pick(&["/", "\\", "C:", "c:"]));
        }
        if rng.below(12) == 0 {
            raw.push_str(&"a".repeat(513));
        }
        for i in 0..n {
            if i > 0 {
                raw.push_str(rng.pick(&seps));
            }
            raw.push_str(rng.pick(&components));
        }
        let res = safe_relative_path(&raw, &limits, "prop-archive");
        match res {
            Ok(Some(p)) => {
                ok_paths += 1;
                assert!(!p.is_absolute(), "raw {raw:?} -> absolute {:?}", p);
                assert!(
                    !p.components().any(|c| matches!(
                        c,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )),
                    "raw {raw:?} produced escaping path {:?}",
                    p
                );
                for comp in p.components() {
                    if let Component::Normal(s) = comp {
                        let s = s.to_string_lossy();
                        assert!(!s.is_empty());
                        assert!(s != "." && s != "..");
                        assert!(!s.ends_with(' ') && !s.ends_with('.'));
                    }
                }
                let root = Path::new("DEST-ROOT");
                let joined = root.join(&p);
                assert!(
                    joined.strip_prefix(root).is_ok(),
                    "joined {:?} escaped root",
                    joined
                );
                // No `..` component in a successful path even if raw had dots that were
                // skipped: an explicit ".." component must always refuse.
                if raw
                    .split(|c| c == '/' || c == '\\')
                    .any(|seg| seg == "..")
                {
                    panic!("raw {raw:?} with .. was accepted as {:?}", p);
                }
            }
            Ok(None) => {
                assert!(
                    raw.split(|c| c == '/' || c == '\\')
                        .all(|seg| seg.is_empty() || seg == "."),
                    "raw {raw:?} normalized to empty"
                );
            }
            Err(e) => {
                refused += 1;
                assert!(matches!(e, UpdateError::Archive { .. }), "raw {raw:?}: {e:?}");
            }
        }
    }
    assert!(ok_paths > 100, "property exercised too few accepted paths");
    assert!(refused > 100, "property exercised too few refusals");
}

// ---------------------------------------------------------------------------
// Ed25519 signatures: generated payloads verify and any tamper fails
// ---------------------------------------------------------------------------

#[test]
fn property_signature_verifies_and_tampering_any_byte_fails() {
    let mut rng = Rng::new(0x5eed_0003);
    for round in 0..10 {
        let (signing, verifying) = generate_keypair().unwrap();
        let pub_hex = hex_encode(verifying.as_bytes());
        let pub_b64 = base64::engine::general_purpose::STANDARD.encode(verifying.as_bytes());
        let len = rng.below(120) as usize;
        let payload: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let sig = sign_bytes(&payload, &signing);
        verify_signature(&payload, &sig, Some(&pub_hex), "prop").unwrap();
        verify_signature(&payload, &sig, Some(&pub_b64), "prop").unwrap();
        verify_signature(&payload, &format!("{sig}\n"), Some(&pub_hex), "prop").unwrap();
        // Uppercase signature text is refused.
        assert!(verify_signature(&payload, &sig.to_uppercase(), Some(&pub_hex), "prop").is_err());
        // Wrong key always fails.
        let (other_signing, other_verifying) = generate_keypair().unwrap();
        let other_pub = hex_encode(other_verifying.as_bytes());
        assert!(verify_signature(&payload, &sig, Some(&other_pub), "prop").is_err());
        assert!(verify_signature(
            &payload,
            &sign_bytes(&payload, &other_signing),
            Some(&pub_hex),
            "prop"
        )
        .is_err());
        // Tampering the signature at a random position fails.
        let mut sig_bytes = sig.clone().into_bytes();
        let pos = rng.below(128) as usize;
        sig_bytes[pos] = if sig_bytes[pos] == b'0' { b'1' } else { b'0' };
        let bad_sig = String::from_utf8(sig_bytes).unwrap();
        assert!(
            verify_signature(&payload, &bad_sig, Some(&pub_hex), "prop").is_err(),
            "round {round}: tampered signature accepted"
        );
        // Tampering the payload at a random byte (when non-empty) fails.
        if !payload.is_empty() {
            for _ in 0..4 {
                let mut changed = payload.clone();
                let idx = rng.below(payload.len() as u64) as usize;
                changed[idx] ^= 1 << (rng.below(8) as u32);
                let e = verify_signature(&changed, &sig, Some(&pub_hex), "prop").unwrap_err();
                assert!(matches!(e, UpdateError::Signature { .. }), "{e:?}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Manifest parser: generated malformed JSON/value mutations never panic
// ---------------------------------------------------------------------------

#[test]
fn property_manifest_parser_is_total_and_rejects_malformed_mutations() {
    let artifact = b"artifact-bytes";
    let sha = hex_encode(&sha2::Sha256::digest(artifact));
    let base = serde_json::json!({
        "schema": MANIFEST_SCHEMA,
        "version": "0.2.0",
        "channel": "stable",
        "published_at": "2027-01-01T00:00:00Z",
        "notes_url": "https://example.test/releases/v0.2.0",
        "targets": {
            "windows-x64": {
                "url": "https://example.test/a.zip",
                "sha256": sha,
                "size": artifact.len() as u64,
            }
        }
    });
    let mut rng = Rng::new(0x5eed_0004);
    let fields = [
        "schema",
        "version",
        "channel",
        "published_at",
        "notes_url",
        "targets",
    ];
    let garbage_values: Vec<serde_json::Value> = vec![
        serde_json::Value::Null,
        serde_json::json!(0),
        serde_json::json!(-1),
        serde_json::json!(1.5),
        serde_json::json!(true),
        serde_json::json!(""),
        serde_json::json!("garbage"),
        serde_json::json!("x".repeat(300)),
        serde_json::json!([]),
        serde_json::json!({}),
        serde_json::json!(["a", "b"]),
        serde_json::json!({"nested": {"deep": [1, 2, 3]}}),
    ];
    for i in 0..300 {
        let mut x = base.clone();
        let field = *rng.pick(&fields);
        if field == "targets" && rng.below(3) != 0 {
            let sub = *rng.pick(&["url", "sha256", "size", "missing"]);
            if sub == "missing" {
                x["targets"]["windows-x64"]
                    .as_object_mut()
                    .unwrap()
                    .remove("url");
            } else {
                let value = rng.pick(&garbage_values).clone();
                if value.is_object() && rng.below(2) == 0 {
                    let mut target = base["targets"]["windows-x64"].clone();
                    target[sub] = value;
                    x["targets"] = serde_json::json!({ "windows-x64": target });
                } else {
                    x["targets"]["windows-x64"][sub] = value;
                }
            }
        } else {
            x[field] = rng.pick(&garbage_values).clone();
        }
        let text = serde_json::to_string(&x).unwrap();
        match parse_manifest(text.as_bytes(), "prop") {
            Ok(m) => {
                // Anything that parses must satisfy the manifest invariants.
                assert_eq!(m.schema, MANIFEST_SCHEMA);
                assert!(SemVer::parse(&m.version).is_ok());
                assert!(!m.channel.is_empty() && m.channel.len() <= 32);
                assert!(!m.targets.is_empty());
                for (id, t) in &m.targets {
                    assert!(!id.is_empty());
                    assert_eq!(t.sha256.len(), 64);
                    assert!(t.size >= 1 && t.size <= MAX_ARTIFACT_BYTES);
                }
            }
            Err(e) => {
                assert!(
                    matches!(e, UpdateError::Manifest { .. } | UpdateError::Limit { .. }),
                    "iteration {i}: {e:?}"
                );
            }
        }
    }
    // Arbitrary bytes are always typed errors (never panics).
    for _ in 0..100 {
        let len = rng.below(80) as usize;
        let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        match parse_manifest(&bytes, "prop") {
            Ok(m) => assert_eq!(m.schema, MANIFEST_SCHEMA),
            Err(e) => assert!(
                matches!(e, UpdateError::Manifest { .. } | UpdateError::Limit { .. }),
                "{e:?}"
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Archive roundtrip: generated file trees extract byte-identically
// ---------------------------------------------------------------------------

#[test]
fn property_zip_and_tar_roundtrip_generated_trees() {
    let mut rng = Rng::new(0x5eed_0005);
    let dir = tempfile::tempdir().unwrap();
    for round in 0..8 {
        let count = 1 + rng.below(6) as usize;
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for i in 0..count {
            let depth = rng.below(3);
            let mut name = String::new();
            for d in 0..depth {
                name.push_str(&format!("dir{d}/"));
            }
            name.push_str(&format!("f{i}.txt"));
            if files.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let len = rng.below(65) as usize;
            let data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            files.push((name, data));
        }
        let total_bytes: u64 = files.iter().map(|(_, d)| d.len() as u64).sum();

        // Zip archive.
        let mut zip_cursor = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut zip_cursor);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in &files {
                w.start_file(name.as_str(), opts).unwrap();
                w.write_all(data).unwrap();
            }
            w.finish().unwrap();
        }
        let zip_path = dir.path().join(format!("round-{round}.zip"));
        fs::write(&zip_path, zip_cursor.into_inner()).unwrap();
        let zip_out = dir.path().join(format!("zip-out-{round}"));
        fs::create_dir_all(&zip_out).unwrap();
        let rep = extract_archive(ArchiveKind::Zip, &zip_path, &zip_out).unwrap();
        assert_eq!(rep.files, files.len() as u64);
        assert_eq!(rep.bytes, total_bytes);
        for (name, data) in &files {
            assert_eq!(&fs::read(zip_out.join(name)).unwrap(), data, "{name}");
        }

        // Tar.gz archive built with the tar crate's own writer.
        let mut tar_bytes: Vec<u8> = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, data) in &files {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_mtime(0);
                header.set_cksum();
                builder
                    .append_data(&mut header, Path::new(name), data.as_slice())
                    .unwrap();
            }
            builder.finish().unwrap();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar_bytes).unwrap();
        let tar_path = dir.path().join(format!("round-{round}.tar.gz"));
        fs::write(&tar_path, gz.finish().unwrap()).unwrap();
        let tar_out = dir.path().join(format!("tar-out-{round}"));
        fs::create_dir_all(&tar_out).unwrap();
        let rep = extract_archive(ArchiveKind::TarGz, &tar_path, &tar_out).unwrap();
        assert_eq!(rep.files, files.len() as u64);
        assert_eq!(rep.bytes, total_bytes);
        for (name, data) in &files {
            assert_eq!(&fs::read(tar_out.join(name)).unwrap(), data, "{name}");
        }

        // Every generated name is also accepted by safe_relative_path.
        for (name, _) in &files {
            let rel: Option<PathBuf> =
                safe_relative_path(name, &ExtractLimits::default(), "prop").unwrap();
            assert_eq!(rel, Some(PathBuf::from(name)));
        }
    }
}
