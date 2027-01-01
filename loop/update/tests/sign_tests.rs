mod common;

use std::fs;

use common::TestKey;
use scarpa_update::error::UpdateError;
use scarpa_update::sign::{
    generate_keypair, hex_encode, parse_public_key, read_key_file, resolve_verifying_key,
    sign_bytes, sign_file, verify_signature, write_key_file, EMBEDDED_PUBKEY,
    EMBEDDED_PUBKEY_IS_PROJECT_DEFAULT, PROJECT_UPDATE_PUBKEY,
};

#[test]
fn sign_verify_roundtrip_and_tamper_refusal() {
    let key = TestKey::new();
    let msg = b"exact manifest bytes\n";
    let sig = key.sign(msg);
    assert_eq!(sig.len(), 128);
    assert!(sig.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    verify_signature(msg, &sig, Some(&key.pub_hex), "m").unwrap();
    verify_signature(msg, &format!("{sig}\n"), Some(&key.pub_hex), "m").unwrap();
    // Tampered bytes.
    let err = verify_signature(b"exact manifest bytes", &sig, Some(&key.pub_hex), "m").unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Wrong key.
    let other = TestKey::new();
    let err = verify_signature(msg, &sig, Some(&other.pub_hex), "m").unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Uppercase / short / non-hex signatures.
    for bad in [
        sig.to_uppercase(),
        sig[..126].to_string(),
        format!("{sig}00"),
        "z".repeat(128),
        "".to_string(),
    ] {
        let err = verify_signature(msg, &bad, Some(&key.pub_hex), "m").unwrap_err();
        assert!(matches!(err, UpdateError::Signature { .. }), "{bad:?} -> {err:?}");
    }
}

#[test]
fn public_key_hex_and_base64_forms() {
    let key = TestKey::new();
    let raw = parse_public_key(&key.pub_hex, "k").unwrap();
    assert_eq!(hex_encode(&raw), key.pub_hex);
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
    assert_eq!(parse_public_key(&b64, "k").unwrap(), raw);
    let b64_nopad = base64::engine::general_purpose::STANDARD_NO_PAD.encode(raw);
    assert_eq!(parse_public_key(&b64_nopad, "k").unwrap(), raw);
    assert_eq!(parse_public_key(&key.pub_hex.to_uppercase(), "k").unwrap(), raw);
    for bad in ["", "abcd", "xyz", &"00".repeat(31)] {
        assert!(parse_public_key(bad, "k").is_err(), "{bad:?}");
    }
}

#[test]
fn key_file_roundtrip_refuses_overwrite_and_detects_tamper() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("update.key");
    let (pub_hex, verifying) = write_key_file(&path, false).unwrap();
    assert_eq!(pub_hex, hex_encode(verifying.as_bytes()));
    let key = read_key_file(&path).unwrap();
    assert_eq!(key.verifying_key(), verifying);
    // Refuses overwrite without force.
    let err = write_key_file(&path, false).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
    let old = fs::read(&path).unwrap();
    // With force replaces with a different key.
    let (pub2, _) = write_key_file(&path, true).unwrap();
    assert_ne!(pub2, pub_hex);
    assert_ne!(fs::read(&path).unwrap(), old);
    // Tampered public_key field refuses.
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["public_key"] = "00".repeat(32).into();
    fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    let err = read_key_file(&path).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Wrong schema refuses.
    v["public_key"] = pub2.into();
    v["schema"] = "scarpa.update.key/2".into();
    fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    assert!(read_key_file(&path).is_err());
}

#[test]
fn sign_file_default_and_custom_output() {
    let dir = tempfile::tempdir().unwrap();
    let key_path = dir.path().join("k.json");
    let (pub_hex, _) = write_key_file(&key_path, false).unwrap();
    let manifest = dir.path().join("scarpa-update.json");
    fs::write(&manifest, b"{\"hello\":1}").unwrap();
    let (out, sig, used_pub) = sign_file(&manifest, &key_path, None).unwrap();
    assert_eq!(out, dir.path().join("scarpa-update.json.sig"));
    assert_eq!(used_pub, pub_hex);
    assert_eq!(fs::read_to_string(&out).unwrap(), format!("{sig}\n"));
    verify_signature(b"{\"hello\":1}", &fs::read_to_string(&out).unwrap(), Some(&pub_hex), "m").unwrap();
    let custom = dir.path().join("custom.sig");
    let (out2, sig2, _) = sign_file(&manifest, &key_path, Some(&custom)).unwrap();
    assert_eq!(out2, custom);
    assert_eq!(sig2, sig);
}

#[test]
fn project_update_pubkey_is_committed_real_key_not_placeholder() {
    // The manager's real project update public key (private half only in the CI
    // secret SCARPA_UPDATE_SIGNING_KEY).
    const COMMITTED: &str =
        "2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92";
    const OLD_PLACEHOLDER: &str =
        "02c6274be8cae84eb6affc29b4d38265f1be031aca3281424916293966959195";
    assert_eq!(PROJECT_UPDATE_PUBKEY, COMMITTED);
    assert_ne!(PROJECT_UPDATE_PUBKEY, OLD_PLACEHOLDER);
    assert_eq!(PROJECT_UPDATE_PUBKEY.len(), 64);
    assert!(PROJECT_UPDATE_PUBKEY
        .bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    let raw = parse_public_key(PROJECT_UPDATE_PUBKEY, "project-key").unwrap();
    assert_eq!(raw.len(), 32);
    assert!(raw.iter().any(|&b| b != 0));
    let verifying = resolve_verifying_key(Some(PROJECT_UPDATE_PUBKEY), "project-key").unwrap();
    assert_eq!(hex_encode(verifying.as_bytes()), COMMITTED);
    // Default builds embed the committed project key (no placeholder). A build-time
    // SCARPA_UPDATE_PUBKEY override may replace it for tests/dev, but still parses.
    if EMBEDDED_PUBKEY_IS_PROJECT_DEFAULT {
        assert_eq!(EMBEDDED_PUBKEY, COMMITTED);
    } else {
        assert!(parse_public_key(EMBEDDED_PUBKEY, "embedded").is_ok());
    }
    // Without the secret we cannot produce a signature that verifies under the project
    // key: any fresh key's signature must be rejected.
    let fresh = TestKey::new();
    let sig = fresh.sign(b"manifest bytes");
    let err = verify_signature(b"manifest bytes", &sig, Some(PROJECT_UPDATE_PUBKEY), "m")
        .unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
}

#[test]
fn generated_keypairs_are_distinct_and_sign() {
    let (a, av) = generate_keypair().unwrap();
    let (_b, bv) = generate_keypair().unwrap();
    assert_ne!(av.as_bytes(), bv.as_bytes());
    let sig = sign_bytes(b"hi", &a);
    verify_signature(b"hi", &sig, Some(&hex_encode(av.as_bytes())), "m").unwrap();
    assert!(verify_signature(b"hi", &sig, Some(&hex_encode(bv.as_bytes())), "m").is_err());
}
