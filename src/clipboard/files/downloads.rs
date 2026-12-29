//! O que foi largado na borda de outro computador guarda-se logo nas Transferências deste, sem
//! nunca passar por cima de um ficheiro que já lá esteja.
use std::fs::OpenOptions;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

use super::manifest::Entry;
use super::store;

/// Quantos «nome (n)» se experimentam antes de desistir.
const TRIES: u32 = 1000;

/// Passa o lote inteiro de `root` para `into`; devolve o que lá ficou. `root` sai sempre.
pub fn save(root: &Path, entries: &[Entry], into: &Path) -> Result<Vec<PathBuf>> {
    let saved = store::complete(root, entries).and_then(|tops| {
        std::fs::create_dir_all(into)?;
        tops.iter().map(|top| place(top, into)).collect()
    });
    let _ = std::fs::remove_dir_all(root);
    saved
}

/// Cria sempre em exclusivo: o que existe fica como está.
fn place(from: &Path, into: &Path) -> Result<PathBuf> {
    let name = from.file_name().ok_or_else(|| Error::other("sem nome"))?;
    let folder = from.is_dir();
    for turn in 1..=TRIES {
        let target = into.join(numbered(Path::new(name), turn, folder));
        let made = if folder { std::fs::create_dir(&target) } else { file(from, &target) };
        match made {
            Ok(()) => {
                if folder {
                    for child in std::fs::read_dir(from)? {
                        place(&child?.path(), &target)?;
                    }
                }
                return Ok(target);
            }
            Err(problem) if problem.kind() == ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem),
        }
    }
    Err(Error::other("há demasiados ficheiros com este nome"))
}

/// A ligação mantém a marca «vindo da Internet» do Windows; noutro disco copia-se e marca-se.
fn file(from: &Path, to: &Path) -> Result<()> {
    match std::fs::hard_link(from, to) {
        Err(problem) if problem.kind() != ErrorKind::AlreadyExists => {
            let mut source = std::fs::File::open(from)?;
            let mut copy = OpenOptions::new().write(true).create_new(true).open(to)?;
            std::io::copy(&mut source, &mut copy)?;
            drop(copy);
            crate::files::from_network(to);
            Ok(())
        }
        done => done,
    }
}

/// «foto.jpg» → «foto (2).jpg»; uma pasta leva o número no fim do nome inteiro.
fn numbered(name: &Path, turn: u32, folder: bool) -> PathBuf {
    if turn == 1 {
        return name.into();
    }
    let (stem, end) = match (name.file_stem(), name.extension()) {
        (Some(stem), Some(end)) if !folder => (stem, Some(end)),
        _ => (name.as_os_str(), None),
    };
    let mut made = stem.to_os_string();
    made.push(format!(" ({turn})"));
    if let Some(end) = end {
        made.push(".");
        made.push(end);
    }
    made.into()
}

/// A pasta Transferências desta pessoa.
#[cfg(all(not(test), not(windows)))]
pub async fn folder(_private: &Path) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let asked = tokio::process::Command::new("xdg-user-dir").arg("DOWNLOAD").output().await.ok();
    let asked = asked.map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim_end()));
    Some(asked.filter(|path| path.is_absolute() && *path != home).unwrap_or_else(|| home.join("Downloads")))
}

#[cfg(all(not(test), windows))]
pub async fn folder(_private: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

    let mut wide = std::ptr::null_mut();
    // SAFETY: o sistema dá um texto terminado em zero, que se liberta aqui.
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut wide) == 0;
        let length = if found { (0..).take_while(|&at| *wide.add(at) != 0).count() } else { 0 };
        let path = found.then(|| PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(wide, length))));
        CoTaskMemFree(wide.cast());
        path
    }
}

/// Os ensaios não escrevem nas Transferências de ninguém.
#[cfg(test)]
pub async fn folder(private: &Path) -> Option<PathBuf> {
    Some(private.join("downloads"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, dir: bool, size: u64) -> Entry {
        Entry { path: path.into(), dir, size }
    }

    #[test]
    fn nothing_is_ever_replaced() {
        let base = std::env::temp_dir().join(format!("bindnet-down-{}", std::process::id()));
        let into = base.join("transferencias");
        std::fs::create_dir_all(into.join("pasta")).unwrap();
        std::fs::write(into.join("foto.jpg"), "minha").unwrap();
        std::fs::write(into.join("pasta/meu"), "meu").unwrap();
        let root = base.join("lote");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("foto.jpg"), "dele").unwrap();
        let entries = [entry("foto.jpg", false, 4), entry("pasta", true, 0), entry("pasta/vazio", false, 0)];
        let saved = save(&root, &entries, &into).unwrap();
        assert_eq!(saved, [into.join("foto (2).jpg"), into.join("pasta (2)")]);
        assert_eq!(std::fs::read_to_string(into.join("foto.jpg")).unwrap(), "minha");
        assert_eq!(std::fs::read_to_string(into.join("foto (2).jpg")).unwrap(), "dele");
        assert!(into.join("pasta (2)/vazio").exists() && into.join("pasta/meu").exists() && !root.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
