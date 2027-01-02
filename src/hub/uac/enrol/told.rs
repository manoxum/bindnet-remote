//! O que o painel deste computador sabe da ligação inicial. O código não é segredo: só serve escrito na janela elevada.
use serde::Serialize;

use super::Step;
use crate::hub::{Hub, Peer};

/// Em quem vai ver.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Watches {
    /// `idle`, `waiting`, `code`, `typed` ou `failed`.
    pub state: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub problem: &'static str,
    /// Já se fixou a identidade desse Windows.
    pub linked: bool,
}

/// No Windows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Admits {
    /// `idle`, `waiting` (falta começar no outro) ou `open`.
    pub state: &'static str,
    /// O outro já começou.
    pub asked: bool,
    /// `no`, `local` ou `internet`.
    pub scope: &'static str,
    /// Sobe de cada vez que se aceita começar.
    pub accepted: u64,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub problem: &'static str,
}

const UNSAVED: &str = "Não se pôde guardar a escolha. Por agora ninguém vê, mas confirme-a depois de reiniciar o Bindnet.";

impl Hub {
    pub(in crate::hub) fn uac_watches(&self, node: &str, peer: &Peer) -> Option<Watches> {
        let asked = self.uac.enrol.asked.as_ref().filter(|asked| asked.node == node);
        if asked.is_none() && !peer.can_ask() {
            return None;
        }
        let (state, code, problem) = match asked.map(|asked| &asked.step) {
            None => ("idle", String::new(), ""),
            Some(Step::Waiting(_)) => ("waiting", String::new(), ""),
            Some(Step::Code { code, typed, .. }) => (if *typed { "typed" } else { "code" }, code.clone(), ""),
            Some(Step::Failed(why)) => ("failed", String::new(), *why),
        };
        Some(Watches { state, code, problem, linked: peer.trust.pinned })
    }

    pub(in crate::hub) fn uac_admits(&self, node: &str, peer: &Peer) -> Option<Admits> {
        let state = match self.uac_admitting(node) {
            None => "idle",
            Some(false) => "waiting",
            Some(true) => "open",
        };
        // A um nó trancado não se oferece nada: o agente recusava, e a pessoa aprovava um UAC para nada.
        (peer.can_admit() && !self.session.locks.held(node)).then(|| Admits {
            state,
            asked: self.uac.enrol.promised.contains_key(node),
            scope: peer.trust.scope.word(),
            accepted: self.uac_accepted(),
            problem: if peer.trust.unsaved { UNSAVED } else { "" },
        })
    }
}
