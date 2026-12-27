//! Molduras da câmara e do micro de um celular (90 a 99). Vão numa ligação só delas, por
//! aparelho: nada disto passa pelas filas do controle, da imagem ou do som.
use serde::{Deserialize, Serialize};

/// Celular → computador: o que vai enviar. Começa o uso, e repete-se quando muda.
pub const DEVICE_INFO: u8 = 90;
/// Computador → celular: o que se pede à câmara.
pub const DEVICE_SET: u8 = 91;
/// Dos dois lados: acabou.
pub const DEVICE_STOP: u8 = 92;
/// Uma imagem H.264 (Annex B) inteira.
pub const CAMERA: u8 = 93;
/// Um pacote Opus.
pub const MICROPHONE: u8 = 94;
/// Computador → celular: até onde já entrou no descodificador. É o que o deixa enviar mais.
pub const DEVICE_ACK: u8 = 95;

/// Nenhuma imagem de uma câmara chega perto disto.
const MAX_IMAGE: usize = 4 << 20;
/// O maior pacote Opus possível (120 ms).
const MAX_SOUND: usize = 1276 * 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceInfo {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// `back` ou `front`.
    pub facing: String,
    pub torch: bool,
    /// O que este celular sabe fazer (`720p`, `1080p`, `4k`, `front`, `back`, `torch`).
    pub options: Vec<String>,
}

impl DeviceInfo {
    /// Vem da rede: tamanhos pares e possíveis, textos curtos.
    pub fn read(data: &[u8]) -> Option<DeviceInfo> {
        let mut info: DeviceInfo = serde_json::from_slice(data).ok()?;
        let (long, short) = (info.width.max(info.height), info.width.min(info.height));
        // O micro não tem tamanho.
        if (long, short) != (0, 0) && !((160..=4096).contains(&long) && (120..=2304).contains(&short)) {
            return None;
        }
        (info.width, info.height, info.fps) = (long & !1, short & !1, info.fps.clamp(1, 60));
        info.facing.truncate(info.facing.floor_char_boundary(8));
        info.options.truncate(8);
        info.options.iter_mut().for_each(|option| option.truncate(option.floor_char_boundary(8)));
        Some(info)
    }
}

/// Uma imagem ou um pacote de som.
#[derive(Debug, PartialEq)]
pub struct Piece<'a> {
    pub seq: u32,
    pub micros: u64,
    /// Não depende das anteriores.
    pub key: bool,
    /// Quartos de volta para a direita até ficar de pé.
    pub turns: u8,
    pub data: &'a [u8],
}

/// `CAMERA`: marcas (bit 0 imagem-chave, bits 1 e 2 a rotação), número, instante e dados.
pub fn read_camera(frame: &[u8]) -> Option<Piece<'_>> {
    let (&flags, rest) = frame.split_first()?;
    let piece = read_piece(rest, MAX_IMAGE)?;
    Some(Piece { key: flags & 1 != 0, turns: flags >> 1 & 3, ..piece })
}

/// `MICROPHONE`: número, instante e dados.
pub fn read_microphone(frame: &[u8]) -> Option<Piece<'_>> {
    read_piece(frame, MAX_SOUND)
}

fn read_piece(frame: &[u8], most: usize) -> Option<Piece<'_>> {
    let (seq, rest) = frame.split_first_chunk::<4>()?;
    let (micros, data) = rest.split_first_chunk::<8>()?;
    (!data.is_empty() && data.len() <= most).then(|| Piece { seq: u32::from_be_bytes(*seq), micros: u64::from_be_bytes(*micros), key: true, turns: 0, data })
}

/// `DEVICE_ACK`: número da última e se é preciso uma imagem-chave.
pub fn ack(seq: u32, need_key: bool) -> Vec<u8> {
    [&seq.to_be_bytes()[..], &[need_key as u8]].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(flags: u8, seq: u32, data: &[u8]) -> Vec<u8> {
        [&[flags][..], &seq.to_be_bytes(), &7u64.to_be_bytes(), data].concat()
    }

    #[test]
    fn reads_what_the_phone_sends() {
        assert_eq!(read_camera(&camera(0b101, 9, b"au")), Some(Piece { seq: 9, micros: 7, key: true, turns: 2, data: b"au" }));
        assert_eq!(read_microphone(&camera(0, 9, b"op")[1..]), Some(Piece { seq: 9, micros: 7, key: true, turns: 0, data: b"op" }));
        assert_eq!(ack(258, true), [0, 0, 1, 2, 1]);
    }

    #[test]
    fn broken_pieces_are_refused() {
        let whole = camera(1, 1, b"");
        for size in 0..=whole.len() {
            assert_eq!(read_camera(&whole[..size]), None, "{size}");
            assert_eq!(read_microphone(&whole[..size.min(12)]), None, "{size}");
        }
        assert_eq!(read_camera(&camera(1, 1, &vec![0; MAX_IMAGE + 1])), None);
        assert_eq!(read_microphone(&camera(1, 1, &vec![0; MAX_SOUND + 1])[1..]), None);
    }

    #[test]
    fn broken_descriptions_are_refused() {
        for text in ["", "[7]", "{\"width\":-1}", r#"{"width":90000,"height":720}"#, r#"{"width":1280,"height":3}"#, r#"{"width":1280}"#, "\u{0}"] {
            assert_eq!(DeviceInfo::read(text.as_bytes()), None, "{text}");
        }
        let long = format!(r#"{{"width":720,"height":1281,"fps":900,"facing":"{}","options":["{}"]}}"#, "é".repeat(50), "ç".repeat(50));
        let info = DeviceInfo::read(long.as_bytes()).unwrap();
        assert_eq!((info.width, info.height, info.fps), (1280, 720, 60));
        assert!(info.facing.len() <= 8 && info.options[0].len() <= 8);
        assert!(DeviceInfo::read(b"{}").is_some(), "o micro não diz tamanho");
    }
}
