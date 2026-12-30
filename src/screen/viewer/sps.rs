//! Sem dizer no SPS que não reordena imagens, há descodificadores que guardam várias antes de mostrar
//! a primeira (o da placa VA-API guarda 4: 67 ms a 60 img/s, e num ecrã parado a última nunca aparece).
//! Os nossos codificadores não usam imagens B, por isso acrescenta-se essa indicação quando falta.
use bits::Bits;

mod bits;
#[cfg(test)]
mod tests;

const SPS: u8 = 7;
/// Perfis cujo SPS traz o formato de cor e a profundidade.
const HIGH: [u32; 8] = [100, 110, 122, 244, 44, 83, 86, 118];

/// A imagem com o SPS completado; `None` se já dizia, se não tem SPS ou se não se percebe.
pub fn without_reordering(unit: &[u8]) -> Option<Vec<u8>> {
    // O SPS vem no começo: não se percorre a imagem inteira.
    let head = &unit[..unit.len().min(256)];
    let start = head.windows(4).position(|at| at[..3] == [0, 0, 1] && at[3] & 31 == SPS)? + 3;
    let end = unit[start..].windows(3).position(|at| at == [0, 0, 1] || at == [0, 0, 0]).map_or(unit.len(), |at| start + at);
    let sps = rewrite(&unit[start + 1..end])?;
    Some([&unit[..=start], &sps, &unit[end..]].concat())
}

fn rewrite(payload: &[u8]) -> Option<Vec<u8>> {
    let mut bits = Bits::new(payload);
    let profile = bits.read(8)?;
    bits.read(16)?;
    bits.golomb()?;
    if HIGH.contains(&profile) {
        if bits.golomb()? == 3 {
            bits.read(1)?;
        }
        bits.golomb()?;
        bits.golomb()?;
        // Com matrizes próprias não se mexe.
        if bits.read(2)? & 1 == 1 {
            return None;
        }
    }
    bits.golomb()?;
    match bits.golomb()? {
        0 => drop(bits.golomb()?),
        1 => {
            bits.read(1)?;
            bits.golomb()?;
            bits.golomb()?;
            for _ in 0..bits.golomb()?.min(256) {
                bits.golomb()?;
            }
        }
        _ => {}
    }
    let references = bits.golomb()?;
    bits.read(1)?;
    bits.golomb()?;
    bits.golomb()?;
    if bits.read(1)? == 0 {
        bits.read(1)?;
    }
    bits.read(1)?;
    if bits.read(1)? == 1 {
        for _ in 0..4 {
            bits.golomb()?;
        }
    }
    let described = bits.at();
    let mut out = if bits.read(1)? == 0 {
        // Sem VUI: cria-se uma só com esta indicação (8 marcas a zero antes dela).
        let mut out = bits.first(described);
        out.put(1, 1);
        out.put(0, 8);
        out
    } else {
        let flag = before_restriction(&mut bits)?;
        if bits.read(1)? == 1 {
            return None;
        }
        bits.first(flag)
    };
    // Há restrições; vetores além da borda; sem limites de tamanho; vetores até 2^16.
    out.put(1, 1);
    out.put(1, 1);
    // Uma imagem de folga além das de referência: só com as de referência o VA-API ainda retinha uma.
    for value in [0, 0, 16, 16, 0, (references + 1).min(16)] {
        out.put_golomb(value);
    }
    Some(out.finish())
}

/// Percorre a VUI até à marca das restrições e diz onde ela está.
fn before_restriction(bits: &mut Bits) -> Option<usize> {
    if bits.read(1)? == 1 && bits.read(8)? == 255 {
        bits.read(32)?;
    }
    if bits.read(1)? == 1 {
        bits.read(1)?;
    }
    if bits.read(1)? == 1 {
        bits.read(4)?;
        if bits.read(1)? == 1 {
            bits.read(24)?;
        }
    }
    if bits.read(1)? == 1 {
        bits.golomb()?;
        bits.golomb()?;
    }
    if bits.read(1)? == 1 {
        bits.read(32)?;
        bits.read(32)?;
        bits.read(1)?;
    }
    let mut timed = false;
    for _ in 0..2 {
        if bits.read(1)? == 1 {
            timed = true;
            let count = bits.golomb()?.min(31) + 1;
            bits.read(8)?;
            for _ in 0..count {
                bits.golomb()?;
                bits.golomb()?;
                bits.read(1)?;
            }
            bits.read(20)?;
        }
    }
    if timed {
        bits.read(1)?;
    }
    bits.read(1)?;
    Some(bits.at())
}
