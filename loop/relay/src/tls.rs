//! Ephemeral self-signed TLS identity (rcgen + ring), rustls server config, SHA-256
//! certificate fingerprint, and a loopback-only `status` client config that accepts the
//! local ephemeral certificate (the fingerprint printed at startup is how a human
//! verifies the browser warning; status talks only to loopback).

use std::sync::{Arc, Once};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

use crate::error::RelayError;
use crate::token::hex_encode;

static PROVIDER_ONCE: Once = Once::new();

/// Install the ring crypto provider as the process default (idempotent). Called before
/// any rustls config is built so both rcgen and rustls use the same provider.
pub fn ensure_crypto_provider() {
    PROVIDER_ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// SHA-256 fingerprint of a DER certificate, lowercase hex (64 chars).
pub fn cert_fingerprint_hex(cert_der: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(cert_der);
    hex_encode(&hasher.finalize())
}

/// Colon-separated fingerprint form for logs: `ab:cd:...`.
pub fn colon_fingerprint(hex: &str) -> String {
    hex.as_bytes()
        .chunks(2)
        .map(|c| std::str::from_utf8(c).unwrap_or("??").to_string())
        .collect::<Vec<_>>()
        .join(":")
}

/// Ephemeral self-signed certificate + private key for one relay session.
#[derive(Clone)]
pub struct TlsIdentity {
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    fingerprint_hex: String,
}

impl std::fmt::Debug for TlsIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsIdentity")
            .field("fingerprint", &self.fingerprint_hex)
            .field("cert_bytes", &self.cert_der.len())
            .finish()
    }
}

impl TlsIdentity {
    /// Generate a fresh ECDSA P-256 self-signed certificate valid for `sans`
    /// (DNS names and IP address strings).
    pub fn generate(sans: &[String]) -> Result<Self, RelayError> {
        ensure_crypto_provider();
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(sans.to_vec())
                .map_err(|e| RelayError::Tls(format!("cannot generate self-signed certificate: {e}")))?;
        let cert_der = cert.der().as_ref().to_vec();
        let key_der = signing_key.serialize_der();
        let fingerprint_hex = cert_fingerprint_hex(&cert_der);
        Ok(Self {
            cert_der,
            key_der,
            fingerprint_hex,
        })
    }

    pub fn cert_der(&self) -> &[u8] {
        &self.cert_der
    }

    pub fn fingerprint_hex(&self) -> &str {
        &self.fingerprint_hex
    }

    pub fn fingerprint_colon(&self) -> String {
        colon_fingerprint(&self.fingerprint_hex)
    }

    /// rustls server configuration with this certificate (TLS 1.2 + 1.3 via ring).
    pub fn server_config(&self) -> Result<ServerConfig, RelayError> {
        ensure_crypto_provider();
        let certs = vec![CertificateDer::from(self.cert_der.clone())];
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone()));
        ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|e| RelayError::Tls(format!("rustls server config: {e}")))
    }
}

/// Certificate verifier that accepts any certificate. Used ONLY by the `status` command
/// against the loopback relay (`127.0.0.1` / `::1`), whose ephemeral certificate cannot
/// be in any trust store; it is never used for outbound or LAN connections.
#[derive(Debug)]
struct AcceptLoopbackCert {
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for AcceptLoopbackCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Client config that accepts the loopback relay's ephemeral certificate.
/// LOOPBACK ONLY: see [`AcceptLoopbackCert`].
pub fn loopback_client_config() -> Result<ClientConfig, RelayError> {
    ensure_crypto_provider();
    let provider = rustls::crypto::ring::default_provider();
    let verifier = Arc::new(AcceptLoopbackCert {
        provider: Arc::new(provider),
    });
    Ok(ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth())
}
