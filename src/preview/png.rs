//! Um PNG sem compressão (para a extensão do GNOME, que o lê sem mais nada) e o base64 em que vai.
use super::Preview;

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, byte| (0..8).fold(crc ^ u32::from(*byte), |crc, _| crc >> 1 ^ 0xEDB8_8320 * (crc & 1)))
}

fn chunk(png: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    let body = [name, data].concat();
    png.extend((data.len() as u32).to_be_bytes());
    png.extend(&body);
    png.extend(crc(&body).to_be_bytes());
}

impl Preview {
    /// Sai num quadrado, com o resto transparente: a extensão desenha ícones quadrados e esticava-a.
    pub fn png(&self) -> Vec<u8> {
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let side = width.max(height);
        let (left, top) = ((side - width) / 2, (side - height) / 2);
        // Cada linha começa por um 0 (sem filtro).
        let mut raw = vec![0; side * (side * 4 + 1)];
        for (row, pixels) in self.rgba.chunks(width * 4).enumerate() {
            let at = (top + row) * (side * 4 + 1) + 1 + left * 4;
            raw[at..at + pixels.len()].copy_from_slice(pixels);
        }
        let mut zlib = vec![0x78, 0x01];
        let blocks = raw.chunks(0xffff).count();
        for (at, block) in raw.chunks(0xffff).enumerate() {
            let size = block.len() as u16;
            zlib.push(u8::from(at + 1 == blocks));
            zlib.extend(size.to_le_bytes());
            zlib.extend((!size).to_le_bytes());
            zlib.extend(block);
        }
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), byte| ((a + u32::from(*byte)) % 65521, (b + (a + u32::from(*byte)) % 65521) % 65521));
        zlib.extend((b << 16 | a).to_be_bytes());
        let head = [&(side as u32).to_be_bytes()[..], &(side as u32).to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut png, b"IHDR", &head);
        chunk(&mut png, b"IDAT", &zlib);
        chunk(&mut png, b"IEND", &[]);
        png
    }
}

pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let bytes = [part[0], *part.get(1).unwrap_or(&0), *part.get(2).unwrap_or(&0)];
        let all = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for at in 0..4 {
            text.push(if at <= part.len() { ABC[(all >> (18 - 6 * at)) as usize & 63] as char } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_form_is_the_standard_one() {
        assert_eq!((base64(b"Man"), base64(b"Ma"), base64(b"M")), ("TWFu".into(), "TWE=".into(), "TQ==".into()));
        assert_eq!(crc(b"IEND"), 0xae42_6082);
    }
}
