//! A moldura `CARRY` da travessia por referência: os tipos, a mensagem e o que se lê na referência.
use std::path::PathBuf;

use crate::wire::frames::Side;

/// Os tipos de `CARRY` da travessia por referência (0 e 1 são os do arrasto a continuar).
pub const CANCEL: u8 = 0;
pub const GHOST: u8 = 2;
pub const SEND: u8 = 3;
pub const BACK: u8 = 4;
/// O `GHOST` e o `BACK` de uma janela: depois do lote vão largura e altura (milésimos do ecrã, u16) e
/// o título. Só a quem disse `window_ghost`.
pub const WINDOW: u8 = 5;
pub const WINDOW_BACK: u8 = 6;
/// A miniatura do que atravessa: largura, altura (u16) e os píxeis RGBA. Só a quem disse `previews`.
pub const PREVIEW: u8 = 7;
/// Para onde o que está à vista lá pode seguir: o monitor (255: o conjunto) e, por cada lado, o lado, o
/// tamanho do nome e o nome. Só a quem disse `ways`.
pub const WAYS: u8 = 8;
/// As portas à volta do monitor que mostra este nó, na grelha de quem o mostra: como `WAYS`, sem lote.
/// Só a quem disse `shown_ways`.
pub const SHOWN_WAYS: u8 = 9;
/// Largado numa dessas portas, com o rato de quem mostra: o lote e o lado. Só a quem mandou `SHOWN_WAYS`.
pub const ONWARDS: u8 = 10;

pub(super) fn ways_message(batch: u32, screen: Option<u8>, ways: &[(Side, String)]) -> Vec<u8> {
    let mut data = message(WAYS, batch, "");
    data.push(screen.unwrap_or(u8::MAX));
    for (side, name) in ways {
        let name: String = name.chars().take(60).collect();
        data.extend([*side as u8, name.len() as u8]);
        data.extend(name.as_bytes());
    }
    data
}

/// O lote, o monitor (`None`: o conjunto) e as portas, uma por lado.
type Ways = (u32, Option<u8>, Vec<(Side, String)>);

/// `None`, estragado.
pub(super) fn read_ways(data: &[u8]) -> Option<Ways> {
    let (head, mut rest) = data.split_at_checked(5)?;
    let batch = u32::from_be_bytes(head[..4].try_into().ok()?);
    let mut ways: Vec<(Side, String)> = vec![];
    while let Some((&[side, size], more)) = rest.split_first_chunk::<2>() {
        let (name, more) = more.split_at_checked(size.into())?;
        let side = Side::from_byte(side).filter(|side| !ways.iter().any(|way| way.0 == *side))?;
        ways.push((side, String::from_utf8_lossy(name).chars().filter(|c| !c.is_control()).collect()));
        rest = more;
    }
    Some((batch, Some(head[4]).filter(|screen| *screen != u8::MAX), ways))
}

pub fn message(kind: u8, batch: u32, label: &str) -> Vec<u8> {
    [&[kind][..], &batch.to_be_bytes(), label.as_bytes()].concat()
}

/// O esqueleto de uma janela: `back`, devolvido a quem a levou com o rato dele.
pub(super) fn window_message(back: bool, batch: u32, (wide, high): (u16, u16), title: &str) -> Vec<u8> {
    let kind = if back { WINDOW_BACK } else { WINDOW };
    let title: String = title.chars().filter(|c| !c.is_control()).take(60).collect();
    [&[kind][..], &batch.to_be_bytes(), &wide.to_be_bytes(), &high.to_be_bytes(), title.as_bytes()].concat()
}

/// O tamanho (limitado a um ecrã) e o título; `None`, estragado.
pub(super) fn read_window(data: &[u8]) -> Option<((u16, u16), String)> {
    let (size, title) = data.split_at_checked(4)?;
    let side = |at: usize| u16::from_be_bytes([size[at], size[at + 1]]).clamp(1, 1000);
    let title = String::from_utf8_lossy(&title[..title.len().min(256)]).chars().filter(|c| !c.is_control()).take(60).collect();
    Some(((side(0), side(2)), title))
}

/// O que se lê na referência: o primeiro nome (com `/` se for pasta) e quantos mais.
pub(super) fn label(paths: &[PathBuf]) -> String {
    let first = paths.first().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut first: String = first.chars().filter(|c| !c.is_control()).take(60).collect();
    if paths.first().is_some_and(|path| path.is_dir()) {
        first.push('/');
    }
    match paths.len() {
        0 | 1 => first,
        more => format!("{first} (+{})", more - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ways_survive_the_trip_and_a_broken_one_is_refused() {
        let ways = vec![(Side::Left, "Sala".to_string()), (Side::Right, "Escritório".repeat(6))];
        let data = ways_message(7, Some(1), &ways);
        assert_eq!(data[0], WAYS);
        assert_eq!(read_ways(&data[1..]), Some((7, Some(1), ways)));
        assert_eq!(read_ways(&ways_message(7, None, &[])[1..]), Some((7, None, vec![])));
        assert_eq!(read_ways(&data[1..data.len() - 1]), None, "cortado a meio");
        assert_eq!(read_ways(&[0, 0, 0, 7, 255, 9, 0]), None, "um lado que não existe");
        assert_eq!(read_ways(&[0, 0, 0, 7, 255, 1, 0, 1, 0]), None, "o mesmo lado duas vezes");
    }
}
