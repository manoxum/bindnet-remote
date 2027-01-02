//! As duas chaves de cada acordo: a que se usa para assinar para o nó e a que ele diz usar para aqui.
//! A segunda vem de fora: só serve depois de a pessoa a autorizar, comparando a impressão.
use std::path::Path;

use bindnet_uac::{PublicKey, fingerprint, parse_key};

use super::keys;
use super::scope::{Scope, scope};
use crate::hub::Peer;
use crate::wire::messages::Greeting;

#[derive(Clone, Copy, Default)]
pub struct Trust {
    /// A minha, para este nó Windows.
    pub mine: Option<PublicKey>,
    /// A dele, para este computador.
    pub theirs: Option<PublicKey>,
    /// Já se fixou aqui a identidade do ajudante dele.
    pub pinned: bool,
    /// Por onde ele pode ver os pedidos deste computador.
    pub scope: Scope,
    /// A última escolha não se guardou: vale «Não», mesmo que o ficheiro diga outra coisa.
    pub unsaved: bool,
}

impl Trust {
    /// A minha em hexadecimal, para lha dizer.
    pub fn offered(&self) -> String {
        self.mine.map(|key| hex(&key)).unwrap_or_default()
    }

    /// Ao painel: a chave que ele disse (para o comando de autorizar) e as duas impressões.
    pub fn told(&self) -> [String; 3] {
        let print = |key: Option<PublicKey>| key.map(|key| fingerprint(&key)).unwrap_or_default();
        [self.theirs.map(|key| hex(&key)).unwrap_or_default(), print(self.theirs), print(self.mine)]
    }
}

pub(super) fn hex(key: &PublicKey) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Apresentou-se: um Windows que controlamos fica com uma chave pronta a autorizar, e de quem nos
/// controla guarda-se a que ele disse (só 64 algarismos hexadecimais).
pub fn met(dir: &Path, peer: &mut Peer, greeting: &Greeting) {
    let mine = (greeting.os == "windows" && peer.node.is_mine_to_control()).then(|| keys::identity(dir, &peer.node.id)).flatten();
    peer.trust.mine = mine.as_ref().map(|identity| identity.public());
    // Só um Windows tem o que autorizar (os testes correm noutros sistemas).
    let asked = cfg!(any(windows, test)) && peer.node.drives_me();
    peer.trust.pinned = mine.is_some() && keys::pinned(dir, &peer.node.id).is_some() && keys::word(dir, &peer.node.id).is_some();
    if !peer.trust.unsaved {
        peer.trust.scope = scope(dir, &peer.node.id, &peer.node.key);
    }
    peer.trust.theirs = asked.then(|| parse_key(&greeting.uac_key)).flatten();
}
