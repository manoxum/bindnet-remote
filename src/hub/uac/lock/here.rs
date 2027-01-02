//! Do lado do Windows bloqueado: confere-se de quem vem e transporta-se. O PIN vai cifrado até ao `bindnet-uac`, que é quem decide.
use std::collections::VecDeque;

use bindnet_uac::PublicKey;
use bindnet_uac::lock::{ASK_SIZE, REQUEST_SIZE};

use super::super::scope::Scope;
use crate::hub::{Hub, Peer};
use crate::link::Session;
use crate::wire::frames::UNLOCK_TOLD;
use crate::wire::messages::Abilities;

/// Um pedido e o PIN que se lhe segue: quem controla não precisa de mais.
const EACH: usize = 2;

/// De quem é cada mensagem entregue ao ajudante, que responde por ordem, e se levava um PIN. Sem nó: já saiu.
#[derive(Default)]
pub struct Unlocking(VecDeque<(Option<String>, bool)>);

impl Hub {
    /// De quem controla: o pedido de uma oferta, ou o PIN cifrado.
    pub(in crate::hub) fn unlock_asked(&mut self, node: &str, message: Vec<u8>) {
        let pin = message.len() == ASK_SIZE;
        let waiting = &self.uac.unlock.0;
        let free = waiting.iter().filter(|(of, _)| of.as_deref() == Some(node)).count() < EACH;
        let fits = pin || message.len() == REQUEST_SIZE;
        if free && fits && self.may_unlock(node) && forward(message) {
            self.uac.unlock.0.push_back((Some(node.into()), pin));
        } else {
            self.unlock_told(node, vec![]);
        }
    }

    /// Do ajudante; `None`: o canal fechou. A quem esperava por uma oferta diz-se que não há; a quem já tinha mandado o PIN
    /// não se diz nada, porque pode ter sido escrito: ao fim do prazo lê que não se sabe.
    pub(in crate::hub) fn unlock_answered(&mut self, answer: Option<Vec<u8>>) {
        if let Some(answer) = answer {
            if let Some((Some(node), _)) = self.uac.unlock.0.pop_front() {
                self.unlock_told(&node, answer);
            }
            return;
        }
        for (node, pin) in std::mem::take(&mut self.uac.unlock.0) {
            if let Some(node) = node.filter(|_| !pin) {
                self.unlock_told(&node, vec![]);
            }
        }
    }

    /// A resposta que ainda vier já não é para ele, mesmo que volte a entrar.
    pub(in crate::hub) fn unlock_left(&mut self, node: &str) {
        for (of, _) in &mut self.uac.unlock.0 {
            of.take_if(|of| of == node);
        }
    }

    fn unlock_told(&self, node: &str, message: Vec<u8>) {
        #[cfg(test)]
        TOLD.with_borrow_mut(|all| all.push((node.into(), message.clone())));
        if let Some(peer) = self.peers.get(node) {
            peer.links.send(UNLOCK_TOLD, message);
        }
    }

    fn may_unlock(&self, node: &str) -> bool {
        Abilities::MINE.unlocks && !self.session.locks.held(node) && self.peers.get(node).is_some_and(Peer::may_unlock)
    }
}

impl Peer {
    /// Projeta este ecrã, pode controlá-lo, está na rede local, e a chave dele foi autorizada a isto à frente deste computador.
    fn may_unlock(&self) -> bool {
        self.showing.is_some() && !self.windowed && !self.monitor && self.node.drives_me() && self.near() && self.trust.theirs.is_some_and(|key| knows(&key))
    }

    /// Por agora, só por cabo, Bluetooth ou rede da casa, na ligação que leva o controle.
    fn near(&self) -> bool {
        // As ligações dos testes não têm um endereço verdadeiro.
        #[cfg(test)]
        if NEAR.get() {
            return true;
        }
        Scope::Local.reaches(self.links.of(Session::Control).as_deref())
    }
}

fn knows(key: &PublicKey) -> bool {
    #[cfg(all(windows, not(test)))]
    return crate::input::uac_unlocks(key);
    #[cfg(test)]
    return super::super::AUTHORIZED.with_borrow(|keys| keys.contains(key));
    #[cfg(all(not(windows), not(test)))]
    {
        _ = key;
        false
    }
}

/// `false`: não há ajudante à espera.
fn forward(message: Vec<u8>) -> bool {
    #[cfg(all(windows, not(test)))]
    return crate::input::uac_unlock_forward(message);
    #[cfg(test)]
    return HELPER.get() && {
        ASKED.with_borrow_mut(|all| all.push(message));
        true
    };
    #[cfg(all(not(windows), not(test)))]
    {
        drop(message);
        false
    }
}

// O que os testes veem chegar ao ajudante e a quem controla, e se há ajudante.
#[cfg(test)]
thread_local! {
    pub static NEAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub static HELPER: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    pub static ASKED: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(vec![]) };
    pub static TOLD: std::cell::RefCell<Vec<(String, Vec<u8>)>> = const { std::cell::RefCell::new(vec![]) };
}
