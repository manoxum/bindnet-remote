//! Um quadrado, comprimido sem perdas: píxeis à letra, iguais ao anterior, ou iguais aos da linha de cima. Chega para
//! uma janela de cores lisas, e quem a lê é curto e não confia em nada.
use super::TILE;

/// Os dois bits de cima dizem o quê, os outros quantos menos um.
const SAME: u8 = 0x40;
const ABOVE: u8 = 0x80;
const MOST: usize = 64;
/// O pior caso: tudo à letra.
pub(super) const MAX_PACKED: usize = TILE * TILE * 3 + TILE * TILE / MOST;

pub(super) fn pack(pixels: &[[u8; 3]], width: usize) -> Vec<u8> {
    let run = |from: usize, like: &dyn Fn(usize) -> bool| (from..pixels.len().min(from + MOST)).take_while(|at| like(*at)).count();
    let same = |at: usize| at > 0 && pixels[at] == pixels[at - 1];
    let above = |at: usize| at >= width && pixels[at] == pixels[at - width];
    let mut packed = Vec::new();
    let mut at = 0;
    while at < pixels.len() {
        let (repeated, copied) = (run(at, &same), run(at, &above));
        let count = match repeated.max(copied) {
            0 => {
                let count = run(at, &|at| !same(at) && !above(at));
                packed.push(count as u8 - 1);
                packed.extend(pixels[at..at + count].iter().flatten());
                count
            }
            most => {
                packed.push(if repeated == most { SAME } else { ABOVE } | (most as u8 - 1));
                most
            }
        };
        at += count;
    }
    packed
}

/// Exatamente `count` píxeis, sem sobrar nada; senão `None`.
pub(super) fn unpack(mut packed: &[u8], width: usize, count: usize) -> Option<Vec<[u8; 3]>> {
    let mut pixels: Vec<[u8; 3]> = Vec::with_capacity(count);
    while let Some((what, rest)) = packed.split_first() {
        let many = usize::from(what & 0x3F) + 1;
        packed = rest;
        if pixels.len() + many > count {
            return None;
        }
        match what & 0xC0 {
            0 => {
                let (literal, rest) = packed.split_at_checked(many * 3)?;
                pixels.extend(literal.as_chunks::<3>().0);
                packed = rest;
            }
            SAME => pixels.extend(std::iter::repeat_n(*pixels.last()?, many)),
            ABOVE => {
                for _ in 0..many {
                    pixels.push(*pixels.get(pixels.len().checked_sub(width)?)?);
                }
            }
            _ => return None,
        }
    }
    (pixels.len() == count).then_some(pixels)
}
