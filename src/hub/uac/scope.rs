//! Por onde um nó pode ver os UAC deste Windows. Escolhe-se na janela elevada (`given.rs`); na dúvida, não pode.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::hub::debug;
use crate::link::Link;

/// Perguntar ao sistema por que placa se sai custa, e isto vê-se em cada mensagem de quem responde.
const FRESH: Duration = Duration::from_secs(1);

/// Sem nada escolhido, por lado nenhum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

/// A marca de um acordo, para guardar em ficheiro sem lá pôr a chave.
pub(super) fn agreement(key: &str) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key.as_bytes()).expect("HMAC aceita qualquer tamanho");
    mac.update(b"bindnet-uac-view-v1");
    mac.finalize().into_bytes()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests;
