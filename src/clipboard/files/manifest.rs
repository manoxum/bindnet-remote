//! A lista de um lote: o que chega da rede valida-se inteiro antes de se tocar no disco.
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

pub const MAX_ENTRIES: usize = 500;
pub const MAX_DEPTH: usize = 16;
pub const MAX_NAME: usize = 255;
pub const MAX_PATH: usize = 1024;
/// O Explorador não passa muito dos 260 carateres, já com a pasta onde se guarda.
pub const MAX_PATH_WINDOWS: usize = 200;
pub const MAX_LIST: u64 = 128 << 10;
pub const MAX_TOTAL: u64 = 512 << 20;

/// Caminho relativo com `/`; uma pasta vem sempre antes do que tem dentro.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dir: bool,
}

pub fn read(data: &[u8], windows: bool) -> Result<Vec<Entry>, &'static str> {
    if data.len() as u64 > MAX_LIST {
        return Err("a lista de ficheiros é grande demais");
    }
    let entries: Vec<Entry> = serde_json::from_slice(data).map_err(|_| "a lista de ficheiros não se percebe")?;
    check(&entries, windows)?;
    Ok(entries)
}

/// Recusa o lote inteiro à primeira falha.
pub fn check(entries: &[Entry], windows: bool) -> Result<(), &'static str> {
    if entries.is_empty() || entries.len() > MAX_ENTRIES {
        return Err("o número de ficheiros passa do limite (500)");
    }
    let (mut seen, mut folders, mut total) = (HashSet::new(), HashSet::new(), 0u64);
    for entry in entries {
        let long = entry.path.len() > MAX_PATH || windows && entry.path.encode_utf16().count() > MAX_PATH_WINDOWS;
        if long || entry.path.split('/').count() > MAX_DEPTH {
            return Err("um caminho é comprido ou fundo demais");
        }
        if !entry.path.split('/').all(|part| allowed(part, windows)) {
            return Err("um nome de ficheiro não é aceite");
        }
        // Sem distinguir maiúsculas: no Windows um escrevia por cima do outro.
        if !seen.insert(entry.path.to_lowercase()) {
            return Err("há nomes repetidos");
        }
        if entry.path.rsplit_once('/').is_some_and(|(parent, _)| !folders.contains(parent)) {
            return Err("a lista não bate certo");
        }
        if entry.dir {
            folders.insert(entry.path.as_str());
        }
        total = total.checked_add(entry.size).filter(|total| *total <= MAX_TOTAL && !(entry.dir && entry.size > 0)).ok_or("os ficheiros passam de 512 MB")?;
    }
    Ok(())
}

fn allowed(name: &str, windows: bool) -> bool {
    let plain = !matches!(name, "" | "." | "..") && name.len() <= MAX_NAME && !name.chars().any(|c| c == '\\' || c.is_control());
    plain && !(windows && (name.ends_with(['.', ' ']) || name.contains(['<', '>', ':', '"', '|', '?', '*']) || reserved(name)))
}

/// Nomes de aparelhos do Windows, com ou sem extensão.
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|port| stem.strip_prefix(port).is_some_and(|rest| rest.chars().count() == 1 && "0123456789¹²³".contains(rest)));
    numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> Entry {
        Entry { path: path.into(), size: 1, dir: false }
    }

    fn folder(path: &str) -> Entry {
        Entry { path: path.into(), size: 0, dir: true }
    }

    #[test]
    fn nothing_leaves_the_folder() {
        for path in ["", "/a", "a/", "..", "../a", "a/../b", "./a", "a//b", "a\\b", "a\0b", "a\nb"] {
            assert!(check(&[folder("a"), file(path)], false).is_err(), "{path:?}");
        }
        assert!(check(&[folder(".."), file("../a")], false).is_err());
        assert!(check(&[folder("a"), file("a/b"), file("c d.txt")], false).is_ok());
    }

    #[test]
    fn windows_names_are_refused_there_only() {
        for path in ["a:b", "CON", "nul.txt", "Com1.log", "LPT¹", "a.", "a ", "a?", "a*", "a|b", "<a>", "a\"b"] {
            assert!(check(&[file(path)], true).is_err(), "{path}");
            assert!(check(&[file(path)], false).is_ok(), "{path}");
        }
        assert!(check(&[file("console"), file("com10"), file("a.b")], true).is_ok());
    }

    #[test]
    fn every_limit_holds() {
        let many: Vec<Entry> = (0..=MAX_ENTRIES).map(|at| file(&at.to_string())).collect();
        assert!(check(&many[..MAX_ENTRIES], false).is_ok() && check(&many, false).is_err() && check(&[], false).is_err());
        assert!(check(&[file(&"a".repeat(MAX_NAME + 1))], false).is_err());
        assert!(check(&[file(&"a".repeat(MAX_PATH_WINDOWS + 1))], true).is_err());
        let deep: Vec<Entry> = (1..=MAX_DEPTH + 1).map(|depth| folder(&vec!["a"; depth].join("/"))).collect();
        assert!(check(&deep[..MAX_DEPTH], false).is_ok() && check(&deep, false).is_err());
        for size in [MAX_TOTAL + 1, u64::MAX] {
            assert!(check(&[file("a"), Entry { size, ..file("b") }], false).is_err());
        }
        assert!(check(&[Entry { size: 1, ..folder("a") }], false).is_err());
    }

    #[test]
    fn repeats_and_files_used_as_folders_are_refused() {
        assert!(check(&[file("a"), file("A")], false).is_err());
        assert!(check(&[file("a"), file("a/b")], false).is_err());
        assert!(check(&[file("a/b"), folder("a")], false).is_err());
    }

    #[test]
    fn broken_lists_never_panic() {
        let list = serde_json::to_vec(&[folder("p"), file("p/a")]).unwrap();
        assert_eq!(read(&list, false).unwrap().len(), 2);
        for size in 0..list.len() {
            assert!(read(&list[..size], false).is_err());
        }
        for at in 0..list.len() {
            for value in [0, b'"', b'/', b'.', 0xff] {
                let mut broken = list.clone();
                broken[at] = value;
                let _ = read(&broken, true);
            }
        }
        assert!(read(&vec![b' '; MAX_LIST as usize + 1], false).is_err());
    }
}
