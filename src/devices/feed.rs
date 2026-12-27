//! Entrega unidades inteiras a um GStreamer, no formato do `gdpdepay`: sem ele, o leitor só
//! sabia que uma imagem acabou quando chegasse a seguinte.
use anyhow::{Context, Result};
use tokio::io::AsyncWriteExt;
use tokio::process::ChildStdin;

const BUFFER: u16 = 1;
const CAPS: u16 = 2;
const STREAM_START: u16 = 10318;
const SEGMENT: u16 = 17998;
const TAG: u16 = 20574;
/// Sem valor.
const NONE: u64 = u64::MAX;

pub struct Feed {
    input: ChildStdin,
    /// Instante da primeira unidade: o relógio do celular não é o deste computador.
    first: Option<u64>,
}

impl Feed {
    pub async fn open(mut input: ChildStdin, caps: &str) -> Result<Feed> {
        let head = [
            packet(STREAM_START, NONE, b"GstEventStreamStart, stream-id=(string)bindnet;\0"),
            packet(CAPS, 0, format!("{caps}\0").as_bytes()),
            packet(SEGMENT, NONE, format!("{START}\0").as_bytes()),
        ];
        input.write_all(&head.concat()).await.context(GONE)?;
        Ok(Feed { input, first: None })
    }

    pub async fn push(&mut self, micros: u64, data: &[u8]) -> Result<()> {
        let since = micros.saturating_sub(*self.first.get_or_insert(micros));
        self.input.write_all(&packet(BUFFER, since.saturating_mul(1000), data)).await.context(GONE)
    }

    /// Quartos de volta para a direita a dar a partir da próxima imagem.
    pub async fn turn(&mut self, turns: u8) -> Result<()> {
        let text = format!("GstTagList-stream, taglist=(taglist)\"taglist\\,\\ image-orientation\\=\\(string\\)rotate-{}\\;\";\0", u32::from(turns % 4) * 90);
        self.input.write_all(&packet(TAG, NONE, text.as_bytes())).await.context(GONE)
    }
}

const GONE: &str = "O GStreamer fechou-se.";

const START: &str = concat!(
    "GstEventSegment, segment=(GstSegment)\"segment, flags=(GstSegmentFlags)GST_SEGMENT_FLAG_NONE, rate=(double)1, applied-rate=(double)1, ",
    "format=(GstFormat)time, base=(guint64)0, offset=(guint64)0, start=(guint64)0, stop=(guint64)18446744073709551615, time=(guint64)0, ",
    "position=(guint64)0, duration=(guint64)18446744073709551615;\";"
);

fn packet(kind: u16, nanos: u64, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(62 + data.len());
    // Versão 1.0, sem somas de verificação: com a marca ligada e a soma a zero, nada era aceite.
    out.extend([1, 0, 0, 0]);
    out.extend(kind.to_be_bytes());
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(nanos.to_be_bytes());
    // Duração e posições desconhecidas.
    out.extend([0xff; 24]);
    out.extend([0; 20]);
    out.extend(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::gdp::{self, Parcel};

    #[tokio::test]
    async fn our_own_reader_understands_it() {
        let raw = [packet(CAPS, 0, b"video/x-h264"), packet(TAG, NONE, b"x"), packet(BUFFER, 5_000_000, b"abc")].concat();
        assert_eq!(raw[2], 0, "sem soma de verificação, o gdpdepay não a pode esperar");
        let mut raw = &raw[..];
        let Parcel::Caps(caps) = gdp::read(&mut raw).await.unwrap() else { panic!() };
        let Parcel::Unit(unit) = gdp::read(&mut raw).await.unwrap() else { panic!() };
        assert_eq!((caps.as_str(), unit.key, unit.micros, &unit.data[..]), ("video/x-h264", true, 5000, &b"abc"[..]));
    }
}
