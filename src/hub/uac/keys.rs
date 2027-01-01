//! Uma chave por computador controlado, para um gesto feito para um não servir noutro. Fica só
//! legível pela pessoa; ao lado, o comando a correr no Windows para a autorizar.
use std::io::Write;
use std::path::Path;

use bindnet_uac::{Identity, PublicKey, fingerprint};

use crate::wire::pane::LONGEST_WORD;

fn name(node: &str) -> Option<String> {
    let name: String = node.chars().filter(|one| one.is_ascii_alphanumeric() || matches!(one, '-' | '_')).take(64).collect();
    (!name.is_empty()).then_some(name)
}

/// A identidade do ajudante desse Windows, fixada ao ligar. Nunca se troca sozinha.
pub fn pinned(dir: &Path, node: &str) -> Option<PublicKey> {
    std::fs::read(dir.join("uac").join(format!("{}.pin", name(node)?))).ok()?.try_into().ok()
}

/// A palavra que a pessoa viu nos dois computadores ao ligar. Sem ela não se mostra pedido nenhum.
pub fn word(dir: &Path, node: &str) -> Option<String> {
    let word = std::fs::read_to_string(dir.join("uac").join(format!("{}.word", name(node)?))).ok()?;
    let word = word.trim();
    (!word.is_empty() && word.len() <= LONGEST_WORD && word.chars().all(char::is_alphabetic)).then(|| word.into())
}

pub fn identity(dir: &Path, node: &str) -> Option<Identity> {
    let name = name(node)?;
    let folder = dir.join("uac");
    let secret = folder.join(format!("{name}.key"));
    if let Ok(bytes) = std::fs::read(&secret) {
        return Identity::load(&bytes).inspect(|identity| explain(&folder.join(format!("{name}.txt")), identity));
    }
    std::fs::create_dir_all(&folder).ok()?;
    let (identity, bytes) = Identity::generate()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&secret).ok()?.write_all(&bytes).ok()?;
    explain(&folder.join(format!("{name}.txt")), &identity);
    Some(identity)
}

/// Também para as chaves feitas antes de haver o segundo comando.
fn explain(file: &Path, identity: &Identity) {
    let public = identity.public();
    let hex: String = public.iter().map(|byte| format!("{byte:02x}")).collect();
    let help = format!(
        "No Windows controlado, à frente dele, só um destes.\n\nSó os pedidos de autorização (UAC):\n\n  \
         \"C:\\Program Files\\Bindnet\\app\\bin\\bindnet-uac.exe\" enable {hex}\n\n\
         Também as janelas de administrador, com o teclado inteiro:\n\n  \
         \"C:\\Program Files\\Bindnet\\app\\bin\\bindnet-uac.exe\" enable-windows {hex}\n\n\
         Também o ecrã bloqueado. ATENÇÃO: o outro computador passa a poder escrever o PIN ou a senha e abrir a\n\
         sessão, mesmo sem ninguém à frente deste:\n\n  \
         \"C:\\Program Files\\Bindnet\\app\\bin\\bindnet-uac.exe\" enable-full {hex}\n\n\
         Impressão a comparar: {}\n",
        fingerprint(&public)
    );
    if std::fs::read_to_string(file).ok().as_deref() != Some(&help) {
        let _ = std::fs::write(file, help);
    }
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
        assert!(std::fs::read_to_string(dir.join("uac/na.txt")).unwrap().contains("enable-windows "));
        assert!(std::fs::read_to_string(dir.join("uac/na.txt")).unwrap().contains("enable-full "));
        assert!(identity(&dir, "../").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
