//! Uma chave por computador controlado, para um gesto feito para um não servir noutro. Fica só
//! legível pela pessoa; ao lado, o comando a correr no Windows para a autorizar.
use std::io::Write;
use std::path::Path;

use bindnet_uac::{Identity, fingerprint};

pub fn identity(dir: &Path, node: &str) -> Option<Identity> {
    let name: String = node.chars().filter(|one| one.is_ascii_alphanumeric() || matches!(one, '-' | '_')).take(64).collect();
    if name.is_empty() {
        return None;
    }
    let folder = dir.join("uac");
    let secret = folder.join(format!("{name}.key"));
    if let Ok(bytes) = std::fs::read(&secret) {
        return Identity::load(&bytes);
    }
    std::fs::create_dir_all(&folder).ok()?;
    let (identity, bytes) = Identity::generate()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&secret).ok()?.write_all(&bytes).ok()?;
    let public = identity.public();
    let hex: String = public.iter().map(|byte| format!("{byte:02x}")).collect();
    let help = format!(
        "No Windows controlado, à frente dele:\n\n  \"C:\\Program Files\\Bindnet\\app\\bin\\bindnet-uac.exe\" enable {hex}\n\n\
         Impressão a comparar: {}\n",
        fingerprint(&public)
    );
    let _ = std::fs::write(folder.join(format!("{name}.txt")), help);
    Some(identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_per_node_is_kept() {
        let dir = std::env::temp_dir().join(format!("bindnet-uac-{}", std::process::id()));
        let first = identity(&dir, "nó/../a").unwrap().public();
        assert_eq!(identity(&dir, "nó/../a").unwrap().public(), first);
        assert_ne!(identity(&dir, "b").unwrap().public(), first);
        assert!(std::fs::read_to_string(dir.join("uac/na.txt")).unwrap().contains("enable "));
        assert!(identity(&dir, "../").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
