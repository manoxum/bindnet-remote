//! Onde fica o que chega: `<pasta privada>/remote-clipboard/<nó>/<lote>`, só desta pessoa.
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Result, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::manifest::Entry;

pub fn base(dir: &Path) -> PathBuf {
    dir.join("remote-clipboard")
}

/// No arranque: o que ficou da última vez já não está na área de transferência de ninguém.
pub fn clear(dir: &Path) {
    remove(base(dir));
}

/// Apaga sem atrasar o fio de quem chama.
pub fn remove(path: PathBuf) {
    std::thread::spawn(move || std::fs::remove_dir_all(path));
}

/// A pasta de um lote novo deste nó; ainda não se cria.
pub fn batch(dir: &Path, node: &str) -> Result<PathBuf> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(std::io::Error::other)?;
    let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(of_node(dir, node).join(name))
}

pub fn of_node(dir: &Path, node: &str) -> PathBuf {
    let node: String = node.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    base(dir).join(node)
}

fn folder(path: &Path) -> Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Um ficheiro novo do lote; um que já exista nunca se reescreve. O caminho já foi validado.
pub fn create(root: &Path, path: &str) -> Result<Part> {
    let path = root.join(path);
    folder(path.parent().unwrap_or(root))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&path)?;
    crate::files::from_network(&path);
    Ok(Part(file))
}

pub struct Part(File);

impl Part {
    pub fn write_at(&mut self, data: &[u8], offset: u64) -> Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.write_all(data)
    }
}

/// Cria o que não se envia (pastas e ficheiros vazios) e dá o que vai para a área de
/// transferência. Depois disto só este lote do nó fica.
pub fn complete(root: &Path, entries: &[Entry]) -> Result<Vec<PathBuf>> {
    folder(root)?;
    for entry in entries {
        if entry.dir {
            folder(&root.join(&entry.path))?;
        } else if entry.size == 0 {
            create(root, &entry.path)?;
        }
    }
    Ok(entries.iter().filter(|entry| !entry.path.contains('/')).map(|entry| root.join(&entry.path)).collect())
}

/// Os lotes anteriores deste nó saem.
pub fn prune(root: &Path) {
    let Some(Ok(all)) = root.parent().map(std::fs::read_dir) else { return };
    for old in all.filter_map(|old| old.ok()).map(|old| old.path()).filter(|old| old != root) {
        let _ = std::fs::remove_dir_all(old);
    }
}
