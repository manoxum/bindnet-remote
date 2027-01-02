//! O que cada nó pode fazer neste Windows. Manda o que a janela elevada gravou em HKLM; aqui confere-se de que acordo é, e
//! retira-se logo, mesmo antes de o serviço o tirar de lá. A quem foi autorizado diz-se, só para o mostrar.
use std::path::Path;
use std::time::Duration;

use bindnet_uac::{Grant, PublicKey};
use serde::Serialize;
use tokio::time::Instant;

use super::enrol::{GIVEN, say};
use super::retire::stale;
use super::{Scope, Trust};
use crate::hub::{Hub, Peer};

mod system;
mod taken;

#[cfg(test)]
pub use system::GRANTED;
pub(super) use system::ask;
use system::granted;
use taken::AGAIN;
pub use taken::{Barred, Part};

const OFTEN: Duration = Duration::from_millis(500);

/// Ao painel, dos dois lados.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Given {
    pub uac: &'static str,
    pub pin: bool,
}

impl From<Grant> for Given {
    fn from(grant: Grant) -> Self {
        Self { uac: scope(grant).word(), pin: grant.unlock }
    }
}

fn scope(grant: Grant) -> Scope {
    match (grant.view, grant.far) {
        (false, _) => Scope::No,
        (_, false) => Scope::Local,
        _ => Scope::Internet,
    }
}

impl Trust {
    /// Por onde ele pode ver os pedidos deste computador.
    pub(super) fn scope(&self) -> Scope {
        scope(self.granted)
    }
}

/// Lê de novo, e volta a pedir o que o serviço ainda não tirou.
fn refresh(dir: &Path, peer: &mut Peer) -> bool {
    let Some(key) = peer.trust.theirs else { return false };
    let real = if stale(dir, &peer.node.id, &peer.node.key, &key) { Grant::default() } else { granted(&key) };
    let (now, left) = peer.trust.barred.apply(real);
    if left.is_empty() {
        peer.trust.barred = Barred::default();
    } else if peer.trust.barred.asked.is_none_or(|asked| asked.elapsed() >= AGAIN) {
        peer.trust.barred.asked = Some(Instant::now());
        left.into_iter().for_each(|part| ask(key, part.taken()));
    }
    let changed = peer.trust.granted != now;
    peer.trust.granted = now;
    if peer.can_admit() && peer.trust.said != Some(now.byte()) {
        say(peer, GIVEN, &[now.byte()]);
        peer.trust.said = Some(now.byte());
    }
    changed
}

impl Hub {
    pub(in crate::hub) fn uac_given_tick(&mut self) {
        if self.uac.looked.is_some_and(|looked: Instant| looked.elapsed() < OFTEN) {
            return;
        }
        self.uac.looked = Some(Instant::now());
        self.uac_given_read();
    }

    fn uac_given_read(&mut self) {
        let dir = self.dir.clone();
        let changed = self.peers.values_mut().map(|peer| refresh(&dir, peer)).filter(|changed| *changed).count();
        if changed > 0 {
            self.uac_view_tick();
            self.tell(false);
        }
    }

    /// «Retirar»: vale já, mesmo com o serviço parado.
    pub(in crate::hub) fn uac_take(&mut self, node: Option<&str>, part: Part) {
        for (_, peer) in self.peers.iter_mut().filter(|(id, peer)| node.is_none_or(|node| node == *id) && peer.trust.theirs.is_some()) {
            peer.trust.barred.add(part);
            peer.trust.barred.asked = None;
        }
        self.uac_given_read();
    }

    /// A pessoa autorizou agora na janela elevada: o que tinha retirado antes já não conta.
    pub(super) fn uac_given_anew(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node) {
            (peer.trust.barred, peer.trust.said) = (Barred::default(), None);
        }
        self.uac_given_read();
    }
}

/// Ainda agora pode desbloquear este. Quem decide é o ajudante.
pub(super) fn unlocks(key: &PublicKey, barred: &Barred) -> bool {
    barred.apply(granted(key)).0.unlock
}

#[cfg(test)]
mod tests;
