//! Ligar «ver e responder aos UAC na projeção» entre dois computadores (docs/SoT/uac-view.md, «Ligar»). Cada lado só
//! começa por um gesto da pessoa, e nenhum recomeça sozinho. Aqui está quem vai ver; o lado do Windows é `admit.rs`.
use std::collections::BTreeMap;
use std::time::Duration;

use bindnet_uac::PublicKey;
use bindnet_uac::view::Enrol;
use tokio::time::Instant;

use super::keys;
use crate::hub::{Hub, Peer};
use crate::wire::frames::UAC_ENROL;
use crate::wire::messages::Abilities;

mod admit;
mod heard;
mod line;
mod told;

#[cfg(test)]
pub use line::ELEVATED;
pub use told::{Admits, Watches};

/// Tempo para a pessoa ir de um computador ao outro.
const LASTS: Duration = Duration::from_secs(300);

/// O que vai em cada moldura, no primeiro byte.
pub const LEFT: u8 = 0;
pub const PROMISE: u8 = 1;
pub const REPLY: u8 = 2;
pub const REVEAL: u8 = 3;
pub const RESULT: u8 = 4;
/// Um `Grant`: o que está autorizado agora. A cada ligação e a cada mudança.
pub const GIVEN: u8 = 5;

#[derive(Default)]
pub struct Enrolling {
    /// Neste computador, quem vai passar a ver; um de cada vez.
    asked: Option<Asked>,
    admits: admit::Admitting,
    /// O que outros já prometeram, à espera de que a pessoa o aceite aqui.
    promised: BTreeMap<String, (Vec<u8>, Instant)>,
}

struct Asked {
    node: String,
    since: Instant,
    step: Step,
}

enum Step {
    Waiting(Option<Enrol>),
    /// `typed`: o Windows diz que o código bateu certo. Só muda o que se lê; quem confirma é a pessoa.
    Code {
        code: String,
        helper: PublicKey,
        typed: bool,
    },
    Failed(&'static str),
}

pub(super) fn say(peer: &Peer, kind: u8, data: &[u8]) {
    peer.links.send(UAC_ENROL, [&[kind], data].concat());
}

impl Peer {
    /// Os dois têm com que mostrar um pedido. Até se poder ligar, nenhum o diz.
    fn can_enrol(&self) -> bool {
        Abilities::MINE.shows_uac && !self.node.mobile && self.connected() && self.greeting.as_ref().is_some_and(|greeting| greeting.can.shows_uac)
    }

    /// É um Windows que controlamos.
    pub(in crate::hub) fn can_ask(&self) -> bool {
        self.can_enrol() && self.node.is_mine_to_control() && self.trust.mine.is_some()
    }
}

impl Hub {
    /// A pessoa quer passar a ver, daqui, os pedidos desse Windows.
    pub(in crate::hub) fn uac_watch(&mut self, node: &str) {
        self.uac_forget();
        let Some(peer) = self.peers.get(node).filter(|peer| peer.can_ask() && !peer.gated()) else { return self.tell(false) };
        let Some((enrol, promise)) = peer.trust.mine.and_then(|own| Enrol::start(&own)) else { return };
        say(peer, PROMISE, &promise);
        self.uac.enrol.asked = Some(Asked { node: node.into(), since: Instant::now(), step: Step::Waiting(Some(enrol)) });
        self.tell(false);
    }

    /// Desistiu, ou recomeça.
    pub(in crate::hub) fn uac_forget(&mut self) {
        if let Some(asked) = self.uac.enrol.asked.take()
            && !matches!(asked.step, Step::Failed(_))
            && let Some(peer) = self.peers.get(&asked.node)
        {
            say(peer, LEFT, &[]);
        }
        self.tell(false);
    }

    /// A pessoa viu «Ligado» no Windows e escolheu a palavra: só agora se fixa a identidade.
    pub(in crate::hub) fn uac_pin(&mut self, node: &str, word: &str) {
        let Some(asked) = self.uac.enrol.asked.as_ref().filter(|asked| asked.node == node) else { return };
        let Step::Code { helper, .. } = asked.step else { return };
        if !keys::fits(word) {
            return;
        }
        if keys::pin(&self.dir, node, &helper, word).is_ok() {
            self.uac.enrol.asked = None;
            if let Some(peer) = self.peers.get_mut(node) {
                peer.trust.pinned = true;
            }
        } else {
            self.uac_failed("Não se pôde guardar neste computador.");
        }
        self.tell(false);
    }

    fn uac_failed(&mut self, why: &'static str) {
        if let Some(asked) = self.uac.enrol.asked.as_mut() {
            asked.step = Step::Failed(why);
        }
    }

    /// Do outro computador. Cada lado só ouve o que esperava.
    pub(in crate::hub) fn uac_enrol_frame(&mut self, node: &str, data: &[u8]) {
        let Some((kind, data)) = data.split_first() else { return };
        // Dois Windows podem ligar-se um ao outro: o fim serve aos dois papéis.
        if matches!(*kind, LEFT | REPLY | RESULT) && self.uac.enrol.asked.as_ref().is_some_and(|asked| asked.node == node) {
            self.uac_heard(node, *kind, data);
            self.tell(false);
        }
        if *kind == GIVEN {
            self.uac_was_given(node, data);
        }
        if matches!(*kind, LEFT | PROMISE | REVEAL) {
            self.uac_promised(node, *kind, data);
        }
    }

    /// A ligação caiu toda: o que ia a meio não se retoma.
    pub(in crate::hub) fn uac_enrol_lost(&mut self, node: &str) {
        if self.uac.enrol.asked.as_ref().is_some_and(|asked| asked.node == node && !matches!(asked.step, Step::Code { typed: true, .. })) {
            self.uac_failed("A ligação caiu. Recomece nos dois computadores.");
        }
        self.uac_admit_lost(node);
    }

    pub(in crate::hub) fn uac_enrol_tick(&mut self) {
        self.uac.enrol.promised.retain(|_, (_, since)| since.elapsed() < LASTS);
        if self.uac.enrol.asked.as_ref().is_some_and(|asked| asked.since.elapsed() >= LASTS) {
            self.uac_forget();
        }
        self.uac_admit_tick();
    }
}
