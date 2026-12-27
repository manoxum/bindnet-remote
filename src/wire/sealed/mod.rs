//! Molduras cifradas (AES-256-GCM) sobre a ligação já autenticada.
use anyhow::{Result, ensure};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};

use super::conn::Raw;
use super::frames::{MAX_FRAME, RENEW};
use super::pacts::Pact;
use lock::{Lock, TAG};

mod lock;
#[cfg(test)]
mod tests;

pub struct Reader {
    raw: BufReader<ReadHalf<Raw>>,
    lock: Lock,
    /// O outro lado sabe renovar as chaves (versão 2 do aperto de mão).
    renews: bool,
    /// Por confirmar: a primeira moldura válida prova que quem ligou tem mesmo as chaves.
    pact: Option<Pact>,
    /// Já lida por `confirm`, à espera de ser entregue.
    first: Option<(u8, Vec<u8>)>,
}

pub struct Writer {
    raw: WriteHalf<Raw>,
    lock: Lock,
    renews: bool,
    buffer: Vec<u8>,
}

/// Os dois sentidos de uma ligação, cada um com a sua chave.
pub(super) fn open(raw: Raw, mine: [u8; 32], theirs: [u8; 32], renews: bool, pact: Option<Pact>) -> (Reader, Writer) {
    let (read, write) = tokio::io::split(raw);
    (
        Reader { raw: BufReader::with_capacity(64 << 10, read), lock: Lock::new(theirs), renews, pact, first: None },
        Writer { raw: write, lock: Lock::new(mine), renews, buffer: Vec::new() },
    )
}

impl Reader {
    /// Aberta com a versão 2 do aperto de mão.
    pub fn renews(&self) -> bool {
        self.renews
    }

    /// Espera pela primeira moldura válida, que `read` entrega depois. Um pedido antigo repetido passa
    /// a prova do acordo, mas sem as chaves desta ligação nunca chega aqui.
    pub(super) async fn confirm(&mut self) -> Result<()> {
        self.first = Some(self.next().await?);
        Ok(())
    }

    /// Moldura seguinte: tipo e conteúdo.
    pub async fn read(&mut self) -> Result<(u8, Vec<u8>)> {
        match self.first.take() {
            Some(frame) => Ok(frame),
            None => self.next().await,
        }
    }

    async fn next(&mut self) -> Result<(u8, Vec<u8>)> {
        loop {
            let size = self.raw.read_u32().await? as usize;
            ensure!((1 + TAG..=MAX_FRAME).contains(&size), "moldura inválida");
            let mut frame = vec![0; size];
            self.raw.read_exact(&mut frame).await?;
            let tag: [u8; TAG] = frame[size - TAG..].try_into().expect("a etiqueta tem 16 bytes");
            frame.truncate(size - TAG);
            self.lock.open(&mut frame, tag)?;
            if let Some(pact) = self.pact.take() {
                pact.settle();
            }
            let kind = frame.remove(0);
            if kind == RENEW && self.renews {
                ensure!(frame.is_empty(), "renovação de chave inválida");
                self.lock.renew()?;
                continue;
            }
            return Ok((kind, frame));
        }
    }
}

impl Writer {
    /// A próxima moldura renova a chave.
    #[cfg(test)]
    pub(super) fn wear(&mut self) {
        self.lock.limits.frames = 1;
    }

    #[cfg(test)]
    pub async fn write(&mut self, kind: u8, data: &[u8]) -> Result<()> {
        self.write_with(kind, data, |_| {}).await
    }

    pub async fn write_with(&mut self, kind: u8, data: &[u8], moved: impl Fn(usize)) -> Result<()> {
        self.buffer.clear();
        if self.renews && self.lock.worn() {
            // Sai no mesmo pacote que a moldura a seguir: renovar não custa uma escrita.
            self.seal(RENEW, &[])?;
            self.lock.renew()?;
        }
        ensure!(self.renews || !self.lock.spent(), "a chave deste canal já serviu o máximo: volta-se a ligar");
        self.seal(kind, data)?;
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

    fn seal(&mut self, kind: u8, data: &[u8]) -> Result<()> {
        let size = 1 + data.len() + TAG;
        ensure!(size <= MAX_FRAME, "moldura demasiado grande");
        self.buffer.extend((size as u32).to_be_bytes());
        let start = self.buffer.len();
        self.buffer.push(kind);
        self.buffer.extend(data);
        let tag = self.lock.seal(&mut self.buffer[start..])?;
        self.buffer.extend(tag);
        Ok(())
    }
}
