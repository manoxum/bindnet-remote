//! Pedaços de uma ligação. O deslocamento conta bytes desde o início; o fim ocupa um lugar,
//! para também poder ser confirmado.

/// Vai em tudo o que se envia até chegar a primeira confirmação: qualquer um abre a ligação.
pub const OPEN: u8 = 1;
pub const FIN: u8 = 2;

pub struct Segment {
    pub offset: u64,
    pub flags: u8,
    pub data: Vec<u8>,
}

impl Segment {
    pub fn end(&self) -> u64 {
        self.offset + self.data.len() as u64 + u64::from(self.flags & FIN != 0)
    }

    /// Tira os primeiros `size` bytes; o fim fica com o resto.
    pub fn cut(&mut self, size: usize) -> Segment {
        let rest = self.data.split_off(size);
        let head = Segment { offset: self.offset, flags: self.flags & !FIN, data: std::mem::replace(&mut self.data, rest) };
        self.offset += size as u64;
        head
    }

    pub fn encode(&self, id: u32, flags: u8) -> Vec<u8> {
        let mut frame = Vec::with_capacity(13 + self.data.len());
        frame.extend(id.to_be_bytes());
        frame.extend(self.offset.to_be_bytes());
        frame.push(self.flags | flags);
        frame.extend(&self.data);
        frame
    }

    pub fn decode(mut frame: Vec<u8>) -> Option<(u32, Segment)> {
        let id = u32::from_be_bytes(*frame.first_chunk()?);
        let offset = u64::from_be_bytes(*frame.get(4..)?.first_chunk()?);
        let flags = *frame.get(12)?;
        frame.drain(..13);
        offset.checked_add(frame.len() as u64 + 1)?;
        Some((id, Segment { offset, flags, data: frame }))
    }
}

/// Confirmação: o segmento que a provocou, até onde está tudo recebido e até onde se pode enviar.
#[derive(Clone, Copy)]
pub struct Ack {
    pub echo: u64,
    pub upto: u64,
    pub limit: u64,
}

impl Ack {
    pub fn encode(&self, id: u32) -> Vec<u8> {
        [&id.to_be_bytes()[..], &self.echo.to_be_bytes(), &self.upto.to_be_bytes(), &self.limit.to_be_bytes()].concat()
    }

    pub fn decode(frame: &[u8]) -> Option<(u32, Ack)> {
        let number = |at: usize| Some(u64::from_be_bytes(*frame.get(at..)?.first_chunk()?));
        Some((u32::from_be_bytes(*frame.first_chunk()?), Ack { echo: number(4)?, upto: number(12)?, limit: number(20)? }))
    }
}
