//! Quem é quem por UDP: cada lado mostra uma chave pública feita para este canal, e o outro já
//! recebeu o resumo dela por um canal autenticado. Qualquer outra é recusada no aperto de mão.
use std::sync::Arc;

use anyhow::{Context, Result};
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use ring::signature::Ed25519KeyPair;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::{CryptoProvider, ring as provider, verify_tls13_signature_with_raw_key};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime};
use rustls::server::AlwaysResolvesServerRawPublicKeys;
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::sign::CertifiedKey;
use rustls::version::TLS13;
use rustls::{CertificateError, DigitallySignedStruct, DistinguishedName, Error, SignatureScheme};
use sha2::{Digest, Sha256};

/// As ligações de cada canal, pelo nome com que se apresentam.
pub const DIRECT: &[u8] = b"bindnet-direct/1";
pub const GESTURES: &[u8] = b"bindnet-gestures/1";
pub const PICTURES: &[u8] = b"bindnet-pictures/1";

/// O sha256 da chave que um lado mostra.
pub type Fingerprint = [u8; 32];

pub fn fingerprint(key: &[u8]) -> Fingerprint {
    Sha256::digest(key).into()
}

pub struct Own {
    key: Arc<CertifiedKey>,
    pub public: Vec<u8>,
}

impl Own {
    pub fn new() -> Result<Own> {
        let pair = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).ok().context("o sistema não dá números aleatórios")?;
        let key = provider::sign::any_eddsa_type(&PrivatePkcs8KeyDer::from(pair.as_ref()))?;
        let public = key.public_key().context("chave sem parte pública")?.to_vec();
        Ok(Own { key: Arc::new(CertifiedKey::new(vec![public.clone().into()], key)), public })
    }

    pub fn fingerprint(&self) -> Fingerprint {
        fingerprint(&self.public)
    }

    /// Sem retoma nem dados antes do aperto de mão: nada se pode repetir.
    pub fn server(&self, theirs: Fingerprint, name: &[u8]) -> Result<QuicServerConfig> {
        let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(algorithms()))
            .with_protocol_versions(&[&TLS13])?
            .with_client_cert_verifier(Arc::new(Only(theirs)))
            .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(self.key.clone())));
        config.alpn_protocols = vec![name.to_vec()];
        (config.max_early_data_size, config.send_tls13_tickets) = (0, 0);
        Ok(config.try_into()?)
    }

    pub fn client(&self, theirs: Fingerprint, name: &[u8]) -> Result<QuicClientConfig> {
        let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(algorithms()))
            .with_protocol_versions(&[&TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Only(theirs)))
            .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(self.key.clone())));
        config.alpn_protocols = vec![name.to_vec()];
        (config.enable_early_data, config.resumption) = (false, Resumption::disabled());
        Ok(config.try_into()?)
    }
}

/// Aceita uma única chave.
#[derive(Debug)]
struct Only(Fingerprint);

impl Only {
    fn check(&self, shown: &CertificateDer) -> Result<(), Error> {
        if fingerprint(shown) == self.0 { Ok(()) } else { Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)) }
    }

    fn signed(message: &[u8], shown: &CertificateDer, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature_with_raw_key(message, &SubjectPublicKeyInfoDer::from(shown.as_ref()), signature, &algorithms().signature_verification_algorithms)
    }
}

/// O aviso é por não resistir a computadores quânticos; o canal TCP, que traz estas chaves,
/// usa o mesmo X25519.
#[allow(deprecated)]
fn algorithms() -> CryptoProvider {
    provider::default_provider()
}

const OLD: Error = Error::General(String::new());

impl ServerCertVerifier for Only {
    fn verify_server_cert(&self, shown: &CertificateDer, _: &[CertificateDer], _: &ServerName, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> {
        self.check(shown).map(|()| ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        Err(OLD)
    }

    fn verify_tls13_signature(&self, message: &[u8], shown: &CertificateDer, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        Only::signed(message, shown, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

impl ClientCertVerifier for Only {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(&self, shown: &CertificateDer, _: &[CertificateDer], _: UnixTime) -> Result<ClientCertVerified, Error> {
        self.check(shown).map(|()| ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        Err(OLD)
    }

    fn verify_tls13_signature(&self, message: &[u8], shown: &CertificateDer, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        Only::signed(message, shown, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}
