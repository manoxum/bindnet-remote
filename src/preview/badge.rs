//! O ícone do visor de uma janela: o da aplicação de origem com o do Bindnet pequeno no canto. Sem
//! o de origem, o do Bindnet. Compõe-se aqui uma vez, e serve a página, o visor próprio e o Windows.
use super::{Preview, base64};

pub const SIDE: u16 = 48;
const BADGE: usize = 20;
const BADGE_PIXELS: &[u8] = include_bytes!("brand/badge.rgba");
const PLAIN: &[u8] = include_bytes!("brand/plain.rgba");

pub fn compose(source: Option<Preview>) -> Preview {
    let side = usize::from(SIDE);
    let Some(source) = source.filter(|source| source.width <= SIDE && source.height <= SIDE) else {
        return Preview { width: SIDE, height: SIDE, rgba: PLAIN.to_vec() };
    };
    let (width, height) = (usize::from(source.width), usize::from(source.height));
    let mut rgba = vec![0; side * side * 4];
    for (row, pixels) in source.rgba.chunks(width * 4).enumerate() {
        let at = ((side - height) / 2 + row) * side * 4 + (side - width) / 2 * 4;
        rgba[at..at + pixels.len()].copy_from_slice(pixels);
    }
    for (row, pixels) in BADGE_PIXELS.chunks(BADGE * 4).enumerate() {
        for (column, over) in pixels.chunks(4).enumerate() {
            let at = ((side - BADGE + row) * side + side - BADGE + column) * 4;
            blend(&mut rgba[at..at + 4], over);
        }
    }
    Preview { width: SIDE, height: SIDE, rgba }
}

fn blend(under: &mut [u8], over: &[u8]) {
    let (alpha, rest) = (u32::from(over[3]), 255 - u32::from(over[3]));
    let shown = alpha + u32::from(under[3]) * rest / 255;
    for channel in 0..3 {
        let mixed = u32::from(over[channel]) * alpha + u32::from(under[channel]) * u32::from(under[3]) * rest / 255;
        under[channel] = mixed.checked_div(shown).unwrap_or(0) as u8;
    }
    under[3] = shown as u8;
}

/// A mensagem `VIEW_INFO` com o ícone, entre agentes: a miniatura em base64.
pub fn notice(source: &Preview) -> Vec<u8> {
    serde_json::json!({ "icon": base64(&source.write()) }).to_string().into_bytes()
}

/// A mensagem para o visor daqui: um PNG que ele usa tal como está.
pub fn shown(icon: &Preview) -> Vec<u8> {
    serde_json::json!({ "icon": format!("data:image/png;base64,{}", base64(&icon.png())) }).to_string().into_bytes()
}

/// O ícone que veio da rede, num `VIEW_INFO`: `None` se não é um, ou não bate certo.
pub fn read(data: &[u8]) -> Option<Preview> {
    /// O de 96 × 96 em base64, com folga.
    const LONGEST: usize = 50_000;
    #[derive(serde::Deserialize)]
    struct Notice {
        icon: String,
    }
    if data.len() > LONGEST || !data.starts_with(br#"{"icon":"#) {
        return None;
    }
    Preview::read(&decode(&serde_json::from_slice::<Notice>(data).ok()?.icon)?)
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let (mut bytes, mut bits, mut held) = (Vec::with_capacity(text.len() / 4 * 3), 0u32, 0u32);
    for symbol in text.trim_end_matches('=').bytes() {
        let value = match symbol {
            b'A'..=b'Z' => symbol - b'A',
            b'a'..=b'z' => symbol - b'a' + 26,
            b'0'..=b'9' => symbol - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (held, bits) = (held << 6 | u32::from(value), bits + 6);
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_icon_carries_the_bindnet_badge_in_the_corner() {
        let red = Preview { width: 48, height: 48, rgba: [200, 0, 0, 255].repeat(48 * 48) };
        let made = compose(Some(red.clone()));
        let at = |x: usize, y: usize| made.rgba[(y * 48 + x) * 4..][..4].to_vec();
        assert_eq!(at(4, 4), [200, 0, 0, 255]);
        assert_ne!(at(38, 38), [200, 0, 0, 255]);
        assert_eq!(compose(None).rgba, PLAIN);
    }

    #[test]
    fn what_goes_on_the_wire_comes_back_the_same_and_junk_is_refused() {
        let small = Preview { width: 3, height: 2, rgba: (0..24).collect() };
        assert_eq!(read(&notice(&small)), Some(small));
        for junk in [&br#"{"icon":"%%%%"}"#[..], br#"{"icon":"AAAA"}"#, br#"{"width":1}"#, &[b'{'; 60_000]] {
            assert_eq!(read(junk), None);
        }
    }
}
