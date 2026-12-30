//! A moldura `CARRY` da travessia por referência: os tipos, a mensagem e o que se lê na referência.
use std::path::PathBuf;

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
