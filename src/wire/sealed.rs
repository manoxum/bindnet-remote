//! Molduras cifradas (AES-256-GCM) sobre a ligação já autenticada.
use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit};
use anyhow::{Context, Result, ensure};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};

use super::conn::Raw;
use super::frames::MAX_FRAME;

const TAG: usize = 16;

pub struct Reader {
    raw: BufReader<ReadHalf<Raw>>,
    cipher: Aes256Gcm,
    count: u64,
}

pub struct Writer {
    raw: WriteHalf<Raw>,
    cipher: Aes256Gcm,
    count: u64,
    buffer: Vec<u8>,
}

/// Os dois sentidos de uma ligação, cada um com a sua chave.
pub(super) fn open(raw: Raw, mine: &[u8; 32], theirs: &[u8; 32]) -> (Reader, Writer) {
    let (read, write) = tokio::io::split(raw);
    (
        Reader { raw: BufReader::with_capacity(64 << 10, read), cipher: Aes256Gcm::new(theirs.into()), count: 0 },
        Writer { raw: write, cipher: Aes256Gcm::new(mine.into()), count: 0, buffer: Vec::new() },
    )
}

fn nonce(count: &mut u64) -> [u8; 12] {
    let mut value = [0; 12];
    value[4..].copy_from_slice(&count.to_be_bytes());
    *count += 1;
    value
}

impl Reader {
    /// Moldura seguinte: tipo e conteúdo.
    pub async fn read(&mut self) -> Result<(u8, Vec<u8>)> {
        let size = self.raw.read_u32().await? as usize;
        ensure!((1 + TAG..=MAX_FRAME).contains(&size), "moldura inválida");
        let mut frame = vec![0; size];
        self.raw.read_exact(&mut frame).await?;
        let tag: [u8; TAG] = frame[size - TAG..].try_into().expect("a etiqueta tem 16 bytes");
        frame.truncate(size - TAG);
        let nonce = nonce(&mut self.count);
        self.cipher.decrypt_inout_detached(&nonce.into(), b"", frame.as_mut_slice().into(), &tag.into()).ok().context("moldura alterada ou fora de ordem")?;
        let kind = frame.remove(0);
        Ok((kind, frame))
    }
}

impl Writer {
    #[cfg(test)]
    pub async fn write(&mut self, kind: u8, data: &[u8]) -> Result<()> {
        self.write_with(kind, data, |_| {}).await
    }

    pub async fn write_with(&mut self, kind: u8, data: &[u8], moved: impl Fn(usize)) -> Result<()> {
        let size = 1 + data.len() + TAG;
        ensure!(size <= MAX_FRAME, "moldura demasiado grande");
        self.buffer.clear();
        self.buffer.extend((size as u32).to_be_bytes());
        self.buffer.push(kind);
        self.buffer.extend(data);
        let nonce = nonce(&mut self.count);
        let tag = self.cipher.encrypt_inout_detached(&nonce.into(), b"", (&mut self.buffer[4..]).into()).ok().context("cifra")?;
        self.buffer.extend(tag);
        let mut at = 0;
        while at < self.buffer.len() {
            let more = self.raw.write(&self.buffer[at..]).await?;
            ensure!(more > 0, "ligação fechada a meio de uma moldura");
            at += more;
            moved(more);
        }
        self.raw.flush().await?;
        Ok(())
    }
}
