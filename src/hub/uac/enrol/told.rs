//! O que o painel deste computador sabe da ligação inicial. O código não é segredo: só serve escrito na janela elevada.
use serde::Serialize;

use super::Step;
use crate::hub::uac::given::Given;
use crate::hub::uac::keys;
use crate::hub::{Hub, Peer};

/// Em quem vai ver.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Watches {
    /// `idle`, `waiting`, `code`, `typed`, `failed` ou `offline` (já ligado, e agora sem ligação).
    pub state: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub problem: &'static str,
    /// Já se fixou a identidade desse Windows.
    pub linked: bool,
    /// O que ele diz ter autorizado; nada, se ainda não o disse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given: Option<Given>,
    /// Parado por PIN errados: só se volta a permitir lá.
    pub pin_stopped: bool,
    /// A palavra escolhida aqui. Não sai deste computador.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub word: String,
}

/// No Windows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Admits {
    /// `idle`, `waiting` (falta começar no outro), `open`, ou `away`: agora não se pode dar, só retirar.
    pub state: &'static str,
    /// O outro já começou.
    pub asked: bool,
    pub given: Given,
    /// Parado por PIN errados, até «Voltar a permitir».
    pub pin_stopped: bool,
    /// Sobe de cada vez que se aceita começar.
    pub accepted: u64,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub problem: &'static str,
}

const SLOW: &str = "Já não vale, mas o serviço do Windows ainda não o confirmou. O Bindnet continua a tentar.";

impl Hub {
    pub(in crate::hub) fn uac_watches(&self, node: &str, peer: &Peer) -> Option<Watches> {
        let asked = self.uac.enrol.asked.as_ref().filter(|asked| asked.node == node);
        let away = asked.is_none() && !peer.can_ask();
        if away && (peer.connected() || !peer.trust.pinned || !peer.node.is_mine_to_control()) {
            return None;
        }
        let (state, code, problem) = match asked.map(|asked| &asked.step) {
            None if away => ("offline", String::new(), ""),
            None => ("idle", String::new(), ""),
            Some(Step::Waiting(_)) => ("waiting", String::new(), ""),
            Some(Step::Code { code, typed, .. }) => (if *typed { "typed" } else { "code" }, code.clone(), ""),
            Some(Step::Failed(why)) => ("failed", String::new(), *why),
        };
        let (given, linked) = (peer.trust.given, peer.trust.pinned);
        let word = if linked { keys::word(&self.dir, node).unwrap_or_default() } else { String::new() };
        Some(Watches { state, code, problem, linked, given: given.map(Given::from), pin_stopped: given.is_some_and(|given| given.stopped), word })
    }

    pub(in crate::hub) fn uac_admits(&self, node: &str, peer: &Peer) -> Option<Admits> {
        // A um nó trancado não se oferece nada: o agente recusava, e a pessoa aprovava um UAC para nada.
        let (trust, able) = (&peer.trust, peer.can_admit() && !self.session.locks.held(node));
        let state = match self.uac_admitting(node) {
            _ if !able => "away",
            None => "idle",
            Some(false) => "waiting",
            Some(true) => "open",
        };
        (able || trust.granted.any() || trust.barred.slow()).then(|| Admits {
            state,
            asked: self.uac.enrol.promised.contains_key(node),
            given: trust.granted.into(),
            pin_stopped: trust.granted.stopped,
            accepted: self.uac_accepted(),
            problem: if trust.barred.slow() { SLOW } else { "" },
        })
    }
}
