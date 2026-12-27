//! O VideoToolbox dá cada unidade com o tamanho à frente e guarda à parte o que a descreve;
//! os outros nós esperam H.264 Annex B, com SPS e PPS em cada imagem-chave.

const START: [u8; 4] = [0, 0, 0, 1];
const KEY_PICTURE: u8 = 5;
const PREFIX: usize = 4;

/// Uma imagem pronta a enviar e se se pode começar a ver por ela; `None` se veio partida.
pub fn convert(units: &[u8], sets: impl FnOnce() -> Vec<Vec<u8>>) -> Option<(bool, Vec<u8>)> {
    let (mut rest, mut key) = (units, false);
    let mut body = Vec::with_capacity(units.len() + 128);
    while !rest.is_empty() {
        let size = u32::from_be_bytes(rest.get(..PREFIX)?.try_into().ok()?) as usize;
        let unit = rest.get(PREFIX..PREFIX.checked_add(size)?)?;
        key |= unit.first()? & 31 == KEY_PICTURE;
        body.extend(START);
        body.extend(unit);
        rest = &rest[PREFIX + size..];
    }
    if body.is_empty() {
        return None;
    }
    if key {
        let mut head: Vec<u8> = sets().iter().flat_map(|set| START.iter().chain(set).copied()).collect();
        head.append(&mut body);
        body = head;
    }
    Some((key, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(data: &[u8]) -> Vec<u8> {
        [&(data.len() as u32).to_be_bytes()[..], data].concat()
    }

    #[test]
    fn key_pictures_carry_their_description() {
        let picture = [unit(&[0x06, 1]), unit(&[0x65, 2, 3])].concat();
        let (key, data) = convert(&picture, || vec![vec![0x67, 9], vec![0x68, 8]]).unwrap();
        assert!(key);
        assert_eq!(data, [&START[..], &[0x67, 9], &START, &[0x68, 8], &START, &[0x06, 1], &START, &[0x65, 2, 3]].concat());
        let (key, data) = convert(&unit(&[0x41, 7]), || panic!("só nas imagens-chave")).unwrap();
        assert_eq!((key, data), (false, [&START[..], &[0x41, 7]].concat()));
    }

    #[test]
    fn broken_pictures_are_dropped() {
        for broken in [&[][..], &[0, 0], &[0, 0, 0, 9, 0x65], &[0, 0, 0, 0], &[255, 255, 255, 255, 1]] {
            assert!(convert(broken, Vec::new).is_none(), "{broken:?}");
        }
    }
}
