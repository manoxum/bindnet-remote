//! Uma chave por computador controlado, para um gesto feito para um não servir noutro. Fica só
//! legível pela pessoa; ao lado, o comando a correr no Windows para a autorizar.
use std::io::Write;
use std::path::Path;

use bindnet_uac::{Identity, PublicKey, fingerprint};

use crate::hub::session::near;
use crate::link::Link;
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
    fits(word).then(|| word.into())
}

pub fn fits(word: &str) -> bool {
    !word.is_empty() && word.len() <= LONGEST_WORD && word.chars().all(char::is_alphabetic)
}

/// Fixa a identidade, depois de a pessoa comparar o código. A palavra primeiro: sem ela a identidade não serve.
pub fn pin(dir: &Path, node: &str, helper: &PublicKey, word: &str) -> std::io::Result<()> {
    keep(dir, node, "word", word.as_bytes())?;
    keep(dir, node, "pin", helper)
}

/// Por onde um nó pode ver os UAC deste Windows; sem nada escolhido, por lado nenhum.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    #[default]
    No,
    Local,
    Internet,
}

impl Scope {
    /// Se o controle passa agora por onde se deixa.
    pub fn reaches(self, link: Option<&Link>) -> bool {
        match self {
            Scope::No => false,
            Scope::Local => link.is_some_and(near),
            Scope::Internet => true,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Scope::No => "no",
            Scope::Local => "local",
            Scope::Internet => "internet",
        }
    }
}

pub fn scope(dir: &Path, node: &str) -> Scope {
    let kept = name(node).and_then(|name| std::fs::read_to_string(dir.join("uac").join(format!("{name}.view"))).ok()).unwrap_or_default();
    [Scope::Local, Scope::Internet].into_iter().find(|scope| scope.word() == kept).unwrap_or_default()
}

pub fn keep_scope(dir: &Path, node: &str, scope: Scope) -> std::io::Result<()> {
    keep(dir, node, "view", scope.word().as_bytes())
}

/// Inteiro ou nada: escreve-se ao lado e troca-se.
fn keep(dir: &Path, node: &str, kind: &str, data: &[u8]) -> std::io::Result<()> {
    let name = name(node).ok_or(std::io::ErrorKind::InvalidInput)?;
    let folder = dir.join("uac");
    std::fs::create_dir_all(&folder)?;
    let (file, fresh) = (folder.join(format!("{name}.{kind}")), folder.join(format!("{name}.{kind}.novo")));
    std::fs::write(&fresh, data)?;
    std::fs::rename(fresh, file)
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
