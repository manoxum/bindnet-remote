//! Percorre o que a pessoa copiou. Ligações simbólicas, junções e ficheiros especiais ficam de fora.
use std::fs::Metadata;
use std::path::{Path, PathBuf};

use super::manifest::{Entry, MAX_DEPTH, MAX_ENTRIES, check};

/// O que se olha no máximo, contando o que se ignora.
const MAX_SEEN: usize = 10 * MAX_ENTRIES;
const TOO_MANY: &str = "o número de ficheiros passa do limite (500)";

/// A lista e, pela mesma ordem, de onde se lê cada coisa.
#[derive(Default)]
pub struct Scan {
    pub entries: Vec<Entry>,
    pub sources: Vec<PathBuf>,
    seen: usize,
    /// O que ficou de fora: ligações, especiais, sem se poder ler, nomes que não são texto.
    skipped: usize,
}

/// Lê o disco: corre fora do fio do controle.
pub fn scan(roots: &[PathBuf]) -> Result<Scan, &'static str> {
    let mut found = Scan::default();
    for root in roots {
        found.add(root, "", 1)?;
    }
    if found.skipped > 0 {
        eprintln!("ficheiros a enviar: {} ficaram de fora (ligação, ficheiro especial, sem permissão ou nome que não é texto)", found.skipped);
    }
    if found.entries.is_empty() {
        return Err("não há nada que se possa enviar (ligação simbólica, ficheiro especial, sem permissão ou nome que não é texto)");
    }
    check(&found.entries, false)?;
    Ok(found)
}

impl Scan {
    fn add(&mut self, source: &Path, parent: &str, depth: usize) -> Result<(), &'static str> {
        self.seen += 1;
        if self.seen > MAX_SEEN {
            return Err(TOO_MANY);
        }
        // Um nome que não é texto não se consegue dizer ao outro lado.
        let (Some(name), Ok(data)) = (source.file_name().and_then(|name| name.to_str()), source.symlink_metadata()) else {
            self.skipped += 1;
            return Ok(());
        };
        if !plain(&data) {
            self.skipped += 1;
            return Ok(());
        }
        if self.entries.len() >= MAX_ENTRIES {
            return Err(TOO_MANY);
        }
        let path = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
        self.entries.push(Entry { path: path.clone(), size: if data.is_dir() { 0 } else { data.len() }, dir: data.is_dir() });
        self.sources.push(source.into());
        if !data.is_dir() {
            return Ok(());
        }
        if depth >= MAX_DEPTH {
            return Err("há pastas fundas demais");
        }
        let children = std::fs::read_dir(source).map_err(|_| "não foi possível ler uma pasta")?;
        let mut children: Vec<PathBuf> = children.filter_map(|child| Some(child.ok()?.path())).take(MAX_SEEN + 1).collect();
        children.sort();
        children.iter().try_for_each(|child| self.add(child, &path, depth + 1))
    }
}

/// Só ficheiros e pastas verdadeiros; no Windows as junções também contam como ligações.
fn plain(data: &Metadata) -> bool {
    !data.file_type().is_symlink() && (data.is_file() || data.is_dir())
}

/// Abre sem seguir uma ligação que tenha tomado o lugar do ficheiro depois de listado.
pub async fn open(path: &Path, size: u64) -> std::io::Result<tokio::fs::File> {
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(path).await?;
    let data = file.metadata().await?;
    if !data.is_file() || data.len() != size {
        return Err(std::io::Error::other("o ficheiro mudou de tamanho depois de listado (outro programa está a escrever nele)"));
    }
    Ok(file)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn links_and_special_files_stay_out() {
        let dir = std::env::temp_dir().join(format!("bindnet-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("p/vazia")).unwrap();
        std::fs::write(dir.join("p/a"), "abc").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.join("p/fora")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("p/volta")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("p/s")).unwrap();
        let found = scan(&[dir.join("p"), dir.join("p/fora")]).unwrap();
        let paths: Vec<&str> = found.entries.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, ["p", "p/a", "p/vazia"]);
        assert!(open(&dir.join("p/a"), 3).await.is_ok());
        assert!(open(&dir.join("p/a"), 2).await.is_err());
        assert!(open(&dir.join("p/fora"), 3).await.is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_file_open_elsewhere_goes_but_not_one_that_grew() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bindnet-scan-aberto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("base.db"), [0, 1, 2]).unwrap();
        let mut writer = std::fs::OpenOptions::new().append(true).open(dir.join("base.db")).unwrap();
        let found = scan(&[dir.join("base.db")]).unwrap();
        assert!(open(&found.sources[0], 3).await.is_ok(), "aberto por outro programa, sem mudar");
        writer.write_all(&[3]).unwrap();
        assert!(open(&found.sources[0], 3).await.unwrap_err().to_string().contains("mudou de tamanho"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
