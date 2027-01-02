//! Por onde um nó pode ver os UAC deste Windows. Escolhe-se aqui e fica só neste computador; na dúvida, não pode.
use std::io::ErrorKind::NotFound;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::keys::{keep, name};
use crate::hub::{Hub, debug};
use crate::link::Link;

/// Perguntar ao sistema por que placa se sai custa, e isto vê-se em cada mensagem de quem responde.
const FRESH: Duration = Duration::from_secs(1);

/// Sem nada escolhido, por lado nenhum.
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

/// O cabo, o Bluetooth ou a rede da casa. Uma VPN também usa endereços de casa, mas não conta.
fn near(link: &Link) -> bool {
    static LAST: Mutex<Option<(String, Instant, bool)>> = Mutex::new(None);
    if link.medium.kind != "network" {
        return link.medium.kind == "bluetooth" || debug::is_near(link);
    }
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((remote, at, near)) = last.as_ref()
        && *remote == link.remote
        && at.elapsed() < FRESH
    {
        return *near;
    }
    let near = debug::is_near(link);
    *last = Some((link.remote.clone(), Instant::now(), near));
    near
}

pub fn scope(dir: &Path, node: &str) -> Scope {
    let kept = name(node).and_then(|name| std::fs::read_to_string(dir.join("uac").join(format!("{name}.view"))).ok()).unwrap_or_default();
    [Scope::Local, Scope::Internet].into_iter().find(|scope| scope.word() == kept).unwrap_or_default()
}

/// `false`: não ficou guardado. Uma escolha que não se guarde não deixa lá a anterior.
pub fn keep_scope(dir: &Path, node: &str, scope: Scope) -> bool {
    match scope {
        Scope::No => forget_scope(dir, node) || keep(dir, node, "view", b"no").is_ok(),
        _ => {
            let kept = keep(dir, node, "view", scope.word().as_bytes()).is_ok();
            if !kept {
                forget_scope(dir, node);
            }
            kept
        }
    }
}

/// O acordo acabou: um novo com o mesmo nó volta a começar por «Não».
pub fn forget_scope(dir: &Path, node: &str) -> bool {
    let Some(name) = name(node) else { return false };
    gone(&dir.join("uac").join(format!("{name}.view")))
}

fn gone(file: &Path) -> bool {
    std::fs::remove_file(file).is_ok() || std::fs::symlink_metadata(file).is_err_and(|problem| problem.kind() == NotFound)
}

impl Hub {
    /// «Não» fecha o que estiver aberto, e vale sempre, mesmo que não se guarde.
    pub(in crate::hub) fn uac_scope(&mut self, node: &str, scope: Scope) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let kept = keep_scope(&self.dir, node, scope);
        (peer.trust.scope, peer.trust.unsaved) = (if kept { scope } else { Scope::No }, !kept);
        self.uac_view_tick();
        self.tell(false);
    }

    /// «Retirar o acesso»: ninguém vê por lado nenhum, também quem agora não está na lista.
    pub(in crate::hub) fn uac_clear(&mut self) {
        let dir = self.dir.clone();
        for (node, peer) in &mut self.peers {
            (peer.trust.scope, peer.trust.unsaved) = (Scope::No, !keep_scope(&dir, node, Scope::No));
        }
        for file in std::fs::read_dir(dir.join("uac")).into_iter().flatten().flatten().map(|file| file.path()) {
            if file.extension().is_some_and(|kind| kind == "view") && !gone(&file) {
                eprintln!("não se apagou uma escolha de quem pode ver os pedidos de administrador");
            }
        }
        self.uac_view_tick();
        self.tell(false);
    }
}

#[cfg(test)]
mod tests;
