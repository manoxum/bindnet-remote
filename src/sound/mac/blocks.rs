//! Contas do som: blocos de 5 ms para o Opus e a duração de um pacote que chega.

pub const RATE: usize = 48_000;
pub const CHANNELS: usize = 2;
/// 5 ms: o mesmo bloco dos outros sistemas.
pub const FRAMES: usize = 240;
/// O maior pacote de Opus: 120 ms.
pub const MOST_FRAMES: usize = 5760;

/// Junta o que o sistema dá, em blocos do tamanho que lhe convém, e devolve-o em blocos nossos.
#[derive(Default)]
pub struct Blocks {
    waiting: Vec<f32>,
    /// Instante do primeiro som à espera.
    micros: u64,
}

impl Blocks {
    /// `left` e `right` são os dois canais; num som mono são o mesmo. `each` recebe o instante e
    /// um bloco com os canais intercalados.
    pub fn push(&mut self, micros: u64, left: &[f32], right: &[f32], mut each: impl FnMut(u64, &[f32])) {
        const BLOCK: usize = FRAMES * CHANNELS;
        let before = (self.waiting.len() / CHANNELS * 1_000_000 / RATE) as u64;
        self.micros = micros.saturating_sub(before);
        self.waiting.extend(left.iter().zip(right).flat_map(|(left, right)| [*left, *right]));
        let whole = self.waiting.len() / BLOCK;
        for (index, block) in self.waiting.as_chunks::<BLOCK>().0.iter().enumerate() {
            each(self.micros + (index * FRAMES * 1_000_000 / RATE) as u64, block);
        }
        self.waiting.drain(..whole * BLOCK);
    }
}

/// Amostras por canal de um pacote de Opus (RFC 6716, 3.1); `None` se não é um pacote.
pub fn duration(packet: &[u8]) -> Option<usize> {
    let head = *packet.first()?;
    let each = match head >> 3 {
        mode @ 0..=11 => [480, 960, 1920, 2880][usize::from(mode & 3)],
        mode @ 12..=15 => [480, 960][usize::from(mode & 1)],
        mode => [120, 240, 480, 960][usize::from(mode & 3)],
    };
    let count = match head & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => usize::from(packet.get(1)? & 63),
    };
    Some(each * count).filter(|frames| (1..=MOST_FRAMES).contains(frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_into_equal_blocks() {
        let (mut blocks, mut seen) = (Blocks::default(), vec![]);
        let (left, right) = (vec![1.0; 500], vec![-1.0; 500]);
        blocks.push(1_000_000, &left, &right, |at, block| seen.push((at, block.len(), block[0], block[1])));
        assert_eq!(seen, [(1_000_000, 480, 1.0, -1.0), (1_005_000, 480, 1.0, -1.0)]);
        seen.clear();
        // Sobraram 20 amostras, tocadas 416 µs antes deste bloco.
        blocks.push(2_000_000, &left[..220], &right[..220], |at, block| seen.push((at, block.len(), block[0], block[1])));
        assert_eq!(seen, [(1_999_584, 480, 1.0, -1.0)]);
        assert!(blocks.waiting.is_empty());
    }

    #[test]
    fn reads_how_long_a_packet_is() {
        // CELT de 5 ms estéreo: o que os agentes enviam.
        assert_eq!(duration(&[(29 << 3) | 4, 1, 2]), Some(240));
        assert_eq!(duration(&[(31 << 3) | 1, 0]), Some(1920));
        assert_eq!((duration(&[]), duration(&[3]), duration(&[3, 0]), duration(&[0b11111, 63])), (None, None, None, None));
    }
}
