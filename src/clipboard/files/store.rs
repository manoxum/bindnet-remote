//! Onde fica o que chega: `<pasta privada>/remote-clipboard/<nó>/<lote>`, só desta pessoa.
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Result, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::manifest::Entry;

pub fn base(dir: &Path) -> PathBuf {
    dir.join("remote-clipboard")
}

/// O largado na borda fica à parte: `prune`, que limpa os lotes colados, não lhe pode tocar.
fn drops(dir: &Path) -> PathBuf {
    dir.join("remote-drops")
}

/// No arranque: o que ficou da última vez já não está na área de transferência de ninguém.
pub fn clear(dir: &Path) {
    remove(base(dir));
    remove(drops(dir));
}

/// Nenhum veio de outro computador: são os ficheiros desta pessoa, e um arrasto deles pode mover,
/// como qualquer arrasto. Só a copiar, largar na própria pasta criava uma cópia.
pub fn own(files: &[PathBuf]) -> bool {
    let received = |part: std::path::Component| {
        let part = part.as_os_str();
        part == "remote-clipboard" || part == "remote-drops"
    };
    !files.iter().any(|file| file.components().any(received))
}

/// Apaga sem atrasar o fio de quem chama.
pub fn remove(path: PathBuf) {
    std::thread::spawn(move || std::fs::remove_dir_all(path));
}

/// A pasta de um lote novo deste nó; ainda não se cria.
pub fn batch(dir: &Path, node: &str, dropped: bool) -> Result<PathBuf> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(std::io::Error::other)?;
    let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let root = if dropped { drops(dir) } else { base(dir) };
    Ok(root.join(plain(node)).join(name))
}

pub fn of_node(dir: &Path, node: &str) -> PathBuf {
    base(dir).join(plain(node))
}

fn plain(node: &str) -> String {
    node.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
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
        // Repetir não estraga: um lote que não seguiu completa-se outra vez ao guardar-se.
        } else if entry.size == 0 && !root.join(&entry.path).exists() {
            create(root, &entry.path)?;
        }
    }
    Ok(entries.iter().filter(|entry| !entry.path.contains('/')).map(|entry| root.join(&entry.path)).collect())
}

/// Os lotes anteriores deste nó saem; um mais novo pode estar ainda a chegar.
pub fn prune(root: &Path) {
    let Some(Ok(all)) = root.parent().map(std::fs::read_dir) else { return };
    let born = |path: &Path| path.metadata().and_then(|data| data.created().or_else(|_| data.modified())).ok();
    let mine = born(root);
    for old in all.filter_map(|old| old.ok()).map(|old| old.path()).filter(|old| old != root && born(old) <= mine) {
        let _ = std::fs::remove_dir_all(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasting_never_takes_what_was_dropped_on_the_edge() {
        let dir = std::env::temp_dir().join(format!("bindnet-store-{}", std::process::id()));
        let dropped = batch(&dir, "a", true).unwrap();
        let (old, new) = (batch(&dir, "a", false).unwrap(), batch(&dir, "a", false).unwrap());
        for root in [&dropped, &old, &new] {
            folder(root).unwrap();
        }
        prune(&new);
        assert!(dropped.exists() && new.exists() && !old.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_files_that_never_left_here_may_be_moved() {
        let data = Path::new("/dados");
        assert!(super::own(&["/home/ana/relatorio.db".into()]));
        assert!(!super::own(&[super::batch(data, "node", true).unwrap().join("a.db")]));
        assert!(!super::own(&[super::batch(data, "node", false).unwrap().join("a.db")]));
    }
}
