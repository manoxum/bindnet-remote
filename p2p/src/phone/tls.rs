//! O QUIC com o computador dá só o cifrado: como entre computadores, o certificado não se confere
//! aqui (ninguém se conhece ainda). Quem lá está prova-se por dentro.
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use quinn::crypto::rustls::QuicClientConfig;
use quinn::{ClientConfig, IdleTimeout, TransportConfig, VarInt};
use rustls::client::Resumption;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring as provider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::version::TLS13;
use rustls::{DigitallySignedStruct, Error, SignatureScheme};

const PROTOCOL: &[u8] = b"bindnet-meet/1";
const STREAM_WINDOW: u32 = 4 << 20;

pub fn client() -> Result<ClientConfig> {
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(algorithms()))
        .with_protocol_versions(&[&TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Unproved))
        .with_no_client_auth();
    tls.alpn_protocols = vec![PROTOCOL.to_vec()];
    (tls.enable_early_data, tls.resumption) = (false, Resumption::disabled());
    let mut transport = TransportConfig::default();
    transport
        // Abaixo do tempo com que os NAT esquecem uma porta UDP.
        .keep_alive_interval(Some(Duration::from_secs(15)))
        .max_idle_timeout(Some(IdleTimeout::from(VarInt::from_u32(40_000))))
        // O computador não abre fios no telefone.
        .max_concurrent_bidi_streams(0u32.into())
        .max_concurrent_uni_streams(0u32.into())
        .stream_receive_window(STREAM_WINDOW.into())
        .receive_window((2 * STREAM_WINDOW).into());
    let mut config = ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    config.transport_config(Arc::new(transport));
    Ok(config)
}

#[allow(deprecated)]
fn algorithms() -> CryptoProvider {
    provider::default_provider()
}

#[derive(Debug)]
struct Unproved;

impl ServerCertVerifier for Unproved {
    fn verify_server_cert(&self, _: &CertificateDer, _: &[CertificateDer], _: &ServerName, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, message: &[u8], shown: &CertificateDer, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, shown, signature, &algorithms().signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], shown: &CertificateDer, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, shown, signature, &algorithms().signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        algorithms().signature_verification_algorithms.supported_schemes()
    }
}
