//! Regression test: a standard-base64 Ed25519 public key whose text happens to start
//! with "0x" must parse and verify (the hex `0x` prefix strip must not apply to base64).

use base64::Engine as _;
use scarpa_update::sign::{
    generate_keypair, hex_encode, parse_public_key, sign_bytes, verify_signature,
};

#[test]
fn base64_public_key_starting_with_0x_parses_and_verifies() {
    let mut found = None;
    for _ in 0..100_000 {
        let (signing, verifying) = generate_keypair().unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(verifying.as_bytes());
        if b64.starts_with("0x") {
            found = Some((signing, verifying, b64));
            break;
        }
    }
    let (signing, verifying, b64) =
        found.expect("expected a base64 public key starting with 0x within 100k keys");
    assert!(b64.len() == 44, "standard base64 of 32 bytes: {b64}");
    let parsed = parse_public_key(&b64, "prop").expect("base64 key starting with 0x must parse");
    assert_eq!(parsed, *verifying.as_bytes());
    let sig = sign_bytes(b"prefix regression payload", &signing);
    verify_signature(
        b"prefix regression payload",
        &sig,
        Some(&b64),
        "prop",
    )
    .expect("verification with base64 key starting with 0x");
}

#[test]
fn hex_public_key_with_0x_prefix_still_parses_and_verifies() {
    let (signing, verifying) = generate_keypair().unwrap();
    let hex = format!("0x{}", hex_encode(verifying.as_bytes()));
    assert_eq!(parse_public_key(&hex, "prop").unwrap(), *verifying.as_bytes());
    let sig = sign_bytes(b"hex prefix payload", &signing);
    verify_signature(b"hex prefix payload", &sig, Some(&hex), "prop").unwrap();
}
