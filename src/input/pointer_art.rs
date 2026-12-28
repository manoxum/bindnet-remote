//! O cursor do Bindnet: a seta do sistema pintada no verde do tema.

/// RGB.
const GREEN: [u32; 3] = [0x1F, 0xBF, 0x87];

/// ARGB: o claro passa a verde, o contorno escuro e a transparência ficam como estão.
pub fn tint(pixel: u32) -> u32 {
    let light = [16, 8, 0].into_iter().map(|shift| (pixel >> shift) & 0xFF).max().unwrap_or(0);
    let [red, green, blue] = GREEN.map(|channel| channel * light / 255);
    (pixel & 0xFF00_0000) | (red << 16) | (green << 8) | blue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_turns_green_and_the_outline_stays() {
        assert_eq!(tint(0xFFFF_FFFF), 0xFF1F_BF87);
        assert_eq!(tint(0xFF00_0000), 0xFF00_0000);
        assert_eq!(tint(0x0000_0000), 0);
        assert_eq!(tint(0x80FF_FFFF) >> 24, 0x80);
    }
}
