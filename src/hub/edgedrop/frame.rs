//! A moldura `CARRY` da travessia por referência: os tipos, a mensagem e o que se lê na referência.
use std::path::PathBuf;

/// Os tipos de `CARRY` da travessia por referência (0 e 1 são os do arrasto a continuar).
pub const CANCEL: u8 = 0;
pub const GHOST: u8 = 2;
pub const SEND: u8 = 3;
pub const BACK: u8 = 4;

pub fn message(kind: u8, batch: u32, label: &str) -> Vec<u8> {
    [&[kind][..], &batch.to_be_bytes(), label.as_bytes()].concat()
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
