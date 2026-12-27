//! A chave de um sentido e quanto já serviu. Renova-se sozinha na versão 2: a seguinte deriva da
//! atual por HKDF e a atual esquece-se, sem parar o canal nem trocar mensagens de ida e volta.
use std::time::Duration;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit};
use anyhow::{Context, Result, ensure};
use sha2::Sha256;
use tokio::time::Instant;
use zeroize::Zeroizing;

pub const TAG: usize = 16;
const LABEL: &[u8] = b"bindnet-control-v2 renew";

/// Quanto pode servir uma chave antes de quem envia a trocar.
#[derive(Clone, Copy)]
pub struct Limits {
    pub frames: u64,
    pub bytes: u64,
    pub age: Duration,
}

pub const LIMITS: Limits = Limits { frames: 1 << 32, bytes: 64 << 30, age: Duration::from_secs(3600) };
/// De quantas em quantas molduras se olha para o relógio: ler a hora em cada uma custava tempo.
const LOOK: u64 = 64;

pub struct Lock {
    /// Apaga-se da memória ao ser trocada ou largada; a cifra faz o mesmo ao que calculou com ela.
    key: Zeroizing<[u8; 32]>,
    cipher: Aes256Gcm,
    count: u64,
    bytes: u64,
    since: Instant,
    pub limits: Limits,
}

impl Lock {
    pub fn new(key: [u8; 32]) -> Lock {
        let key = Zeroizing::new(key);
        Lock { cipher: Aes256Gcm::new((&*key).into()), key, count: 0, bytes: 0, since: Instant::now(), limits: LIMITS }
    }

    /// Está na hora de passar à chave seguinte.
    pub fn worn(&self) -> bool {
        self.spent() || (self.count > 0 && self.count.is_multiple_of(LOOK) && self.since.elapsed() > self.limits.age)
    }

    /// Já serviu o máximo: sem renovar, o canal acaba.
    pub fn spent(&self) -> bool {
        self.count >= self.limits.frames || self.bytes >= self.limits.bytes
    }

    pub fn renew(&mut self) -> Result<()> {
        let mut next = Zeroizing::new([0; 32]);
        let derived = hkdf::Hkdf::<Sha256>::from_prk(&*self.key).ok().and_then(|current| current.expand(LABEL, &mut *next).ok());
        derived.context("renovação da chave")?;
        *self = Lock { limits: self.limits, ..Lock::new(*next) };
        Ok(())
    }

    fn nonce(&mut self, size: usize) -> Result<[u8; 12]> {
        // Uma folga de uma moldura: a que anuncia a renovação ainda vai com a chave antiga.
        ensure!(self.count <= self.limits.frames, "a chave deste canal já serviu o máximo");
        let mut value = [0; 12];
        value[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        self.bytes += size as u64;
        Ok(value)
    }

    pub fn seal(&mut self, frame: &mut [u8]) -> Result<[u8; TAG]> {
        let nonce = self.nonce(frame.len())?;
        Ok(self.cipher.encrypt_inout_detached(&nonce.into(), b"", frame.into()).ok().context("cifra")?.into())
    }

    pub fn open(&mut self, frame: &mut [u8], tag: [u8; TAG]) -> Result<()> {
        let nonce = self.nonce(frame.len())?;
        self.cipher.decrypt_inout_detached(&nonce.into(), b"", frame.into(), &tag.into()).ok().context("moldura alterada ou fora de ordem")
    }
}
