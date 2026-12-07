//! `wss://` dialing with a client certificate and pinned relay leaves.
//!
//! An empty pin list keeps the system trust store. A non-empty list trusts
//! only those leaf certificates, so a self-signed relay works without a
//! public CA. `ws://` never reaches this module's connector.

use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::config::model::parse_relay_fingerprint;
use crate::error::{Error, Result};
use crate::obs::client::ConnectionParams;

const PIN_MISMATCH: &str = "server certificate is not in connection.relay_fingerprints";

/// TLS connector for this dial, or `None` to keep the stock `connect_async` path.
///
/// `None` covers plain `ws://` (the certificate fields are ignored) and `wss://`
/// with no client certificate and no pins (system roots, no client auth).
pub(crate) fn connector(params: &ConnectionParams) -> Result<Option<tokio_tungstenite::Connector>> {
    if !is_wss(&params.url)
        || (params.client_certificate_file.is_empty() && params.relay_fingerprints.is_empty())
    {
        return Ok(None);
    }
    let config = client_config(params)?;
    Ok(Some(tokio_tungstenite::Connector::Rustls(Arc::new(config))))
}

fn is_wss(url: &str) -> bool {
    url.len() >= 6 && url[..6].eq_ignore_ascii_case("wss://")
}

fn client_config(params: &ConnectionParams) -> Result<rustls::ClientConfig> {
    let identity = client_identity(params)?;
    let pins = leaf_pins(&params.relay_fingerprints)?;
    if pins.is_empty() {
        install_identity(system_trust_builder(&params.url)?, identity, &params.url)
    } else {
        // The pin is the trust decision. Skipping webpki means a self-signed
        // relay is accepted and a public CA is not also required.
        let builder = rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedLeafVerifier { pins }));
        install_identity(builder, identity, &params.url)
    }
}

fn system_trust_builder(
    url: &str,
) -> Result<rustls::ConfigBuilder<rustls::ClientConfig, rustls::client::WantsClientCert>> {
    let loaded = rustls_native_certs::load_native_certs();
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(loaded.certs);
    if roots.is_empty() {
        return Err(Error::ConnectionFailed {
            url: url.to_string(),
            reason: "system trust store has no usable certificates".into(),
        });
    }
    Ok(rustls::ClientConfig::builder().with_root_certificates(roots))
}

fn install_identity(
    builder: rustls::ConfigBuilder<rustls::ClientConfig, rustls::client::WantsClientCert>,
    identity: Option<ClientIdentity>,
    url: &str,
) -> Result<rustls::ClientConfig> {
    match identity {
        Some(identity) => builder
            .with_client_auth_cert(identity.chain, identity.key)
            .map_err(|_| Error::ConnectionFailed {
                url: url.to_string(),
                reason: "the client certificate could not be used".into(),
            }),
        None => Ok(builder.with_no_client_auth()),
    }
}

struct ClientIdentity {
    chain: Vec<rustls::pki_types::CertificateDer<'static>>,
    key: rustls::pki_types::PrivateKeyDer<'static>,
}

fn client_identity(params: &ConnectionParams) -> Result<Option<ClientIdentity>> {
    if params.client_certificate_file.is_empty() {
        return Ok(None);
    }
    let password = pkcs12_password(&params.client_certificate_password_env)?;
    let pkcs12_bytes = std::fs::read(&params.client_certificate_file).map_err(|error| {
        Error::ConnectionFailed {
            url: params.url.clone(),
            reason: format!("could not read {}: {error}", params.client_certificate_file),
        }
    })?;
    let store = p12_keystore::KeyStore::from_pkcs12(
        &pkcs12_bytes,
        &password,
        p12_keystore::Pkcs12ImportPolicy::Strict,
    )
    .map_err(|error| Error::ConnectionFailed {
        url: params.url.clone(),
        reason: pkcs12_reason(error),
    })?;
    drop(password);
    Ok(Some(identity_from_store(&store, &params.url)?))
}

fn pkcs12_reason(error: p12_keystore::error::Error) -> String {
    match error {
        p12_keystore::error::Error::MacError(_) => {
            "client certificate password was rejected".into()
        }
        _ => "could not read the client certificate".into(),
    }
}

fn identity_from_store(store: &p12_keystore::KeyStore, url: &str) -> Result<ClientIdentity> {
    let Some((_, chain)) = store.private_key_chain() else {
        return Err(Error::ConnectionFailed {
            url: url.to_string(),
            reason: "client certificate file has no private key".into(),
        });
    };
    if chain.certs().is_empty() {
        return Err(Error::ConnectionFailed {
            url: url.to_string(),
            reason: "client certificate file has no certificate".into(),
        });
    }
    let certs = chain
        .certs()
        .iter()
        .map(|cert| rustls::pki_types::CertificateDer::from(cert.as_der().to_vec()))
        .collect();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(chain.key().as_der().to_vec().into());
    Ok(ClientIdentity { chain: certs, key })
}

fn pkcs12_password(env_name: &str) -> Result<String> {
    if env_name.is_empty() {
        return Ok(String::new());
    }
    match std::env::var(env_name) {
        Ok(password) => Ok(password),
        Err(std::env::VarError::NotPresent) => Err(Error::ConfigInvalid(format!(
            "connection.client_certificate_password_env ${env_name} is unset"
        ))),
        Err(std::env::VarError::NotUnicode(_)) => Err(Error::ConfigInvalid(format!(
            "connection.client_certificate_password_env ${env_name} is not valid UTF-8"
        ))),
    }
}

fn leaf_pins(texts: &[String]) -> Result<Vec<[u8; 32]>> {
    texts
        .iter()
        .map(|text| {
            parse_relay_fingerprint(text).ok_or_else(|| {
                Error::ConfigInvalid(
                    "connection.relay_fingerprints entries must be sha256: plus 64 hex digits"
                        .into(),
                )
            })
        })
        .collect()
}

/// Accepts the server only when the leaf's SHA-256 is in `pins`.
///
/// Handshake signatures are still checked. The name is ignored: a relay is
/// often dialed by IP, and the pin already names the exact certificate.
#[derive(Debug)]
struct PinnedLeafVerifier {
    pins: Vec<[u8; 32]>,
}

impl rustls::client::danger::ServerCertVerifier for PinnedLeafVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let digest = Sha256::digest(end_entity.as_ref());
        if self
            .pins
            .iter()
            .any(|pin| pin.as_slice() == digest.as_slice())
        {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::Other(rustls::OtherError(Arc::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    PIN_MISMATCH,
                )))),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &signature_algorithms())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &signature_algorithms())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        signature_algorithms().supported_schemes()
    }
}

fn signature_algorithms() -> rustls::crypto::WebPkiSupportedAlgorithms {
    rustls::crypto::ring::default_provider().signature_verification_algorithms
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    use futures_util::{SinkExt as _, StreamExt as _};
    use sha2::{Digest, Sha256};
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::TcpListener;

    use super::*;
    use crate::config::model::parse_relay_fingerprint;
    use crate::error::Redacted;
    use crate::obs::auth::compute_authentication;
    use crate::obs::client::{ConnectionParams, connect, handshake};

    const OBS_PASSWORD: &str = "obs-stats-fixture-password";
    const PKCS12_PASSWORD: &str = "pkcs12-fixture-password";
    const PKCS12_PASSWORD_ENV: &str = "OBS_STATS_TEST_PKCS12_PASSWORD";
    const SALT: &str = "c2FsdA==";
    const CHALLENGE: &str = "Y2hhbGxlbmdl";

    struct Pkcs12PasswordGuard {
        previous: Option<std::ffi::OsString>,
        _guard: tokio::sync::MutexGuard<'static, ()>,
    }

    impl Pkcs12PasswordGuard {
        async fn set() -> Self {
            static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
            let guard = LOCK
                .get_or_init(|| tokio::sync::Mutex::new(()))
                .lock()
                .await;
            let previous = std::env::var_os(PKCS12_PASSWORD_ENV);
            unsafe { std::env::set_var(PKCS12_PASSWORD_ENV, PKCS12_PASSWORD) };
            Self {
                previous,
                _guard: guard,
            }
        }
    }

    impl Drop for Pkcs12PasswordGuard {
        fn drop(&mut self) {
            match &self.previous {
                Some(value) => unsafe { std::env::set_var(PKCS12_PASSWORD_ENV, value) },
                None => unsafe { std::env::remove_var(PKCS12_PASSWORD_ENV) },
            }
        }
    }

    struct GeneratedCert {
        der: rustls::pki_types::CertificateDer<'static>,
        key_der: Vec<u8>,
        fingerprint: String,
    }

    fn generate_cert() -> GeneratedCert {
        let key = rcgen::KeyPair::generate().expect("generate a test key");
        let params = rcgen::CertificateParams::new(vec!["localhost".to_string()])
            .expect("certificate parameters");
        let cert = params
            .self_signed(&key)
            .expect("self-sign the test certificate");
        let der = cert.der().clone();
        GeneratedCert {
            fingerprint: fingerprint_text(der.as_ref()),
            key_der: key.serialize_der(),
            der,
        }
    }

    fn fingerprint_text(der: &[u8]) -> String {
        let digest = Sha256::digest(der);
        let mut text = String::from("sha256:");
        for byte in digest {
            text.push(char::from(b"0123456789abcdef"[(byte >> 4) as usize]));
            text.push(char::from(b"0123456789abcdef"[(byte & 0xf) as usize]));
        }
        text
    }

    fn write_pkcs12(cert: &GeneratedCert, dir: &tempfile::TempDir) -> std::path::PathBuf {
        let certificate = p12_keystore::Certificate::from_der(cert.der.as_ref()).expect("cert der");
        let private_key = p12_keystore::PrivateKey::from_der(&cert.key_der).expect("key der");
        let chain = p12_keystore::PrivateKeyChain::new("test", private_key, [certificate]);
        let mut store = p12_keystore::KeyStore::new();
        store.add_entry(
            "client",
            p12_keystore::KeyStoreEntry::PrivateKeyChain(chain),
        );
        let pkcs12 = store
            .writer(PKCS12_PASSWORD)
            .write()
            .expect("write a test pkcs12");
        let path = dir.path().join("client.p12");
        std::fs::write(&path, pkcs12).expect("write the pkcs12 file");
        path
    }

    fn connection_params(
        url: String,
        cert_path: &str,
        fingerprints: Vec<String>,
    ) -> ConnectionParams {
        ConnectionParams {
            url,
            password: Some(Redacted::new(OBS_PASSWORD)),
            connect_timeout: Duration::from_secs(5),
            poll_interval: Duration::from_secs(1),
            client_certificate_file: cert_path.to_string(),
            client_certificate_password_env: PKCS12_PASSWORD_ENV.to_string(),
            relay_fingerprints: fingerprints,
        }
    }

    fn server_config(cert: &GeneratedCert, client_leaf: [u8; 32]) -> Arc<rustls::ServerConfig> {
        let config = rustls::ServerConfig::builder()
            .with_client_cert_verifier(Arc::new(PinnedClientVerifier { leaf: client_leaf }))
            .with_single_cert(
                vec![cert.der.clone()],
                rustls::pki_types::PrivateKeyDer::Pkcs8(cert.key_der.clone().into()),
            )
            .expect("test server config");
        Arc::new(config)
    }

    #[derive(Debug)]
    struct PinnedClientVerifier {
        leaf: [u8; 32],
    }

    impl rustls::server::danger::ClientCertVerifier for PinnedClientVerifier {
        fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
            &[]
        }

        fn verify_client_cert(
            &self,
            end_entity: &rustls::pki_types::CertificateDer<'_>,
            _intermediates: &[rustls::pki_types::CertificateDer<'_>],
            _now: rustls::pki_types::UnixTime,
        ) -> std::result::Result<rustls::server::danger::ClientCertVerified, rustls::Error>
        {
            let digest = Sha256::digest(end_entity.as_ref());
            if digest.as_slice() == self.leaf {
                Ok(rustls::server::danger::ClientCertVerified::assertion())
            } else {
                Err(rustls::Error::InvalidCertificate(
                    rustls::CertificateError::Other(rustls::OtherError(Arc::new(
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "client certificate was not presented",
                        ),
                    ))),
                ))
            }
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &rustls::pki_types::CertificateDer<'_>,
            dss: &rustls::DigitallySignedStruct,
        ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
        {
            rustls::crypto::verify_tls12_signature(message, cert, dss, &signature_algorithms())
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &rustls::pki_types::CertificateDer<'_>,
            dss: &rustls::DigitallySignedStruct,
        ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
        {
            rustls::crypto::verify_tls13_signature(message, cert, dss, &signature_algorithms())
        }

        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            signature_algorithms().supported_schemes()
        }
    }

    struct RecordReads<S> {
        inner: S,
        inbound: Arc<Mutex<Vec<u8>>>,
    }

    impl<S: AsyncRead + Unpin> AsyncRead for RecordReads<S> {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            let before = buf.filled().len();
            let poll = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
            if let std::task::Poll::Ready(Ok(())) = &poll {
                let filled = buf.filled();
                self.inbound
                    .lock()
                    .unwrap()
                    .extend_from_slice(&filled[before..]);
            }
            poll
        }
    }

    impl<S: AsyncWrite + Unpin> AsyncWrite for RecordReads<S> {
        fn poll_write(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
        }

        fn poll_flush(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_flush(cx)
        }

        fn poll_shutdown(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    async fn bind() -> (TcpListener, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        (listener, port)
    }

    fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
        !needle.is_empty()
            && haystack
                .windows(needle.len())
                .any(|window| window == needle)
    }

    #[tokio::test]
    async fn tls_with_the_client_certificate_and_matching_pin_opens_the_websocket() {
        let _password = Pkcs12PasswordGuard::set().await;
        let server_cert = generate_cert();
        let client_cert = generate_cert();
        let dir = tempfile::tempdir().unwrap();
        let path = write_pkcs12(&client_cert, &dir);
        let client_leaf = parse_relay_fingerprint(&client_cert.fingerprint).unwrap();
        let config = server_config(&server_cert, client_leaf);
        let (listener, port) = bind().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let tls = tokio_rustls::TlsAcceptor::from(config)
                .accept(stream)
                .await
                .expect("client certificate and pin");
            let mut socket = tokio_tungstenite::accept_async(tls)
                .await
                .expect("websocket");
            let hello = serde_json::json!({
                "op": 0,
                "d": {
                    "obsWebSocketVersion": "5.0.0",
                    "rpcVersion": 1,
                    "authentication": {"challenge": CHALLENGE, "salt": SALT}
                }
            });
            socket
                .send(tokio_tungstenite::tungstenite::Message::Text(
                    hello.to_string(),
                ))
                .await
                .unwrap();
            let message = socket.next().await.unwrap().unwrap();
            let tokio_tungstenite::tungstenite::Message::Text(text) = message else {
                panic!("expected a text frame");
            };
            assert!(
                !text.contains(OBS_PASSWORD),
                "OBS password was sent on the websocket"
            );
            let frame: serde_json::Value = serde_json::from_str(&text).unwrap();
            let authentication = frame["d"]["authentication"].as_str().unwrap();
            assert_eq!(
                authentication,
                compute_authentication(OBS_PASSWORD, SALT, CHALLENGE),
                "OBS challenge-response did not run over wss"
            );
            let identified = serde_json::json!({"op": 2, "d": {"negotiatedRpcVersion": 1}});
            socket
                .send(tokio_tungstenite::tungstenite::Message::Text(
                    identified.to_string(),
                ))
                .await
                .unwrap();
            let _ = tokio::time::timeout(Duration::from_secs(2), socket.next()).await;
        });

        let params = connection_params(
            format!("wss://127.0.0.1:{port}"),
            path.to_str().unwrap(),
            vec![server_cert.fingerprint.to_ascii_uppercase()],
        );
        let mut socket = connect(&params).await.expect("pinned wss dial");
        let version = handshake(&mut socket, &params)
            .await
            .expect("OBS password handshake");
        assert_eq!(version.websocket_version, "5.0.0");
        drop(socket);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_different_server_leaf_is_refused_and_the_password_is_not_sent() {
        let _password = Pkcs12PasswordGuard::set().await;
        let server_cert = generate_cert();
        let other_leaf = generate_cert();
        let client_cert = generate_cert();
        let dir = tempfile::tempdir().unwrap();
        let path = write_pkcs12(&client_cert, &dir);
        let client_leaf = parse_relay_fingerprint(&client_cert.fingerprint).unwrap();
        let config = server_config(&server_cert, client_leaf);
        let (listener, port) = bind().await;
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_task = Arc::clone(&recorded);
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let stream = RecordReads {
                inner: stream,
                inbound: recorded_task,
            };
            let _ = tokio_rustls::TlsAcceptor::from(config).accept(stream).await;
        });

        let params = connection_params(
            format!("wss://127.0.0.1:{port}"),
            path.to_str().unwrap(),
            vec![other_leaf.fingerprint],
        );
        let error = connect(&params).await.expect_err("wrong leaf");
        let reason = error.to_string();
        assert!(
            reason.contains("relay_fingerprints"),
            "pin mismatch was not reported"
        );
        assert!(
            !reason.contains(OBS_PASSWORD),
            "error exposed the OBS password"
        );
        assert!(
            !reason.contains(PKCS12_PASSWORD),
            "error exposed the PKCS#12 password"
        );
        assert!(!reason.contains("BEGIN "), "error contained a PEM block");
        server.await.unwrap();
        let bytes = recorded.lock().unwrap();
        assert!(
            !contains_bytes(&bytes, OBS_PASSWORD.as_bytes()),
            "password bytes appeared on the wire"
        );
        assert!(
            !contains_bytes(&bytes, b"Identify"),
            "OBS identify was sent before the pin check"
        );
    }

    #[tokio::test]
    async fn tls_false_still_opens_ws() {
        let (listener, port) = bind().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = socket.next().await;
        });
        let params = ConnectionParams {
            url: format!("ws://127.0.0.1:{port}"),
            password: Some(Redacted::new(OBS_PASSWORD)),
            connect_timeout: Duration::from_secs(5),
            poll_interval: Duration::from_secs(1),
            client_certificate_file: "/no/such/client.p12".into(),
            client_certificate_password_env: "OBS_STATS_MISSING_PKCS12_PASSWORD".into(),
            relay_fingerprints: vec![format!("sha256:{}", "ab".repeat(32))],
        };
        connect(&params)
            .await
            .expect("ws:// ignores the certificate fields");
        server.await.unwrap();
    }
}
