//! A parte pura: comparar imagens BGRA (linhas de cima para baixo) e escrever o BMP.

/// O lado de um quadrado, em píxeis.
pub const TILE: usize = 64;

/// A cor (azul, verde, vermelho) se a imagem for toda igual; o quarto byte não conta.
pub fn single_colour(pixels: &[u8]) -> Option<[u8; 3]> {
    let (all, _) = pixels.as_chunks::<4>();
    let first = all.first()?;
    all.iter().all(|one| one[..3] == first[..3]).then(|| [first[0], first[1], first[2]])
}

/// Os quadrados (coluna, linha) que mudaram entre duas imagens do mesmo tamanho.
pub fn changed(before: &[u8], after: &[u8], width: usize, height: usize) -> Vec<(usize, usize)> {
    let mut tiles = Vec::new();
    for row in 0..height.div_ceil(TILE) {
        for column in 0..width.div_ceil(TILE) {
            let span = column * TILE * 4..width.min((column + 1) * TILE) * 4;
            let differs = (row * TILE..height.min((row + 1) * TILE)).any(|line| {
                let start = line * width * 4;
                before[start + span.start..start + span.end] != after[start + span.start..start + span.end]
            });
            if differs {
                tiles.push((column, row));
            }
        }
    }
    tiles
}

/// Um BMP de 32 bits sem compressão; a altura negativa diz que as linhas vêm de cima.
pub fn bmp(pixels: &[u8], width: i32, height: i32) -> Vec<u8> {
    const HEADERS: u32 = 14 + 40;
    let size = pixels.len() as u32;
    let mut file = Vec::with_capacity(HEADERS as usize + pixels.len());
    file.extend_from_slice(b"BM");
    for value in [HEADERS + size, 0, HEADERS, 40] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&width.to_le_bytes());
    file.extend_from_slice(&(-height).to_le_bytes());
    // Um plano, 32 bits.
    file.extend_from_slice(&[1, 0, 32, 0]);
    // Compressão, tamanho, resolução (2) e cores (2).
    for value in [0, size, 0, 0, 0, 0] {
        file.extend_from_slice(&u32::to_le_bytes(value));
    }
    file.extend_from_slice(pixels);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_colour_ignores_the_fourth_byte() {
        assert_eq!(single_colour(&[1, 2, 3, 0, 1, 2, 3, 255]), Some([1, 2, 3]));
        assert_eq!(single_colour(&[1, 2, 3, 0, 1, 2, 4, 0]), None);
        assert_eq!(single_colour(&[]), None);
    }

    #[test]
    fn finds_the_tiles_that_changed() {
        // 130 x 70: três colunas e duas linhas, com os últimos quadrados incompletos.
        let (width, height) = (130, 70);
        let before = vec![0; width * height * 4];
        assert!(changed(&before, &before, width, height).is_empty());
        let mut after = before.clone();
        after[(69 * width + 129) * 4] = 1;
        after[(63 * width + 64) * 4] = 1;
        assert_eq!(changed(&before, &after, width, height), [(1, 0), (2, 1)]);
    }

    #[test]
    fn writes_a_top_down_bmp() {
        let file = bmp(&[9; 8], 2, 1);
        assert_eq!(file.len(), 62);
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file[2..6], 62u32.to_le_bytes());
        assert_eq!(file[10..14], 54u32.to_le_bytes());
        assert_eq!(file[18..22], 2i32.to_le_bytes());
        assert_eq!(file[22..26], (-1i32).to_le_bytes());
        assert_eq!(file[28..30], 32u16.to_le_bytes());
        assert_eq!(file[54..], [9; 8]);
    }
}
