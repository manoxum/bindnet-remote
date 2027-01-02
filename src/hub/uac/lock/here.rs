//! Do lado do Windows bloqueado: confere-se de quem vem e transporta-se. O PIN vai cifrado até ao `bindnet-uac`, que é quem decide.
use std::collections::VecDeque;

use bindnet_uac::PublicKey;
use bindnet_uac::lock::{ASK_SIZE, Heard, REQUEST_SIZE};

use crate::hub::{Hub, Peer};
use crate::wire::frames::UNLOCK_TOLD;
use crate::wire::messages::Abilities;

/// O ajudante responde depressa: com mais do que isto à espera, alguém está a mandar de mais.
const MOST: usize = 8;

/// De quem é cada mensagem entregue ao ajudante, que responde por ordem, e se levava um PIN. Sem nó: já saiu.
#[derive(Default)]
pub struct Unlocking {
    waiting: VecDeque<(Option<String>, bool)>,
    /// O canal está aberto, e só o está com a sessão bloqueada.
    pub open: bool,
}

impl Hub {
    /// De quem controla: o pedido de uma oferta, ou o PIN cifrado.
    pub(in crate::hub) fn unlock_asked(&mut self, node: &str, message: Vec<u8>) {
        let pin = message.len() == ASK_SIZE;
        let fits = pin || message.len() == REQUEST_SIZE;
        if self.uac.unlock.waiting.len() < MOST && fits && self.may_open(node) && forward(message) {
            // Uma conversa de cada vez: a resposta ao que pediu antes já não lhe interessa.
            self.unlock_left(node);
            self.uac.unlock.waiting.push_back((Some(node.into()), pin));
        } else {
            self.unlock_says(node, vec![]);
        }
    }

    /// Do ajudante. Fechado o canal, a quem esperava por uma oferta diz-se que não há; a quem já tinha mandado o PIN
    /// não se diz nada, porque pode ter sido escrito: ao fim do prazo lê que não se sabe.
    pub(in crate::hub) fn unlock_answered(&mut self, said: Heard) {
        if let Heard::Answer(answer) = said {
            if let Some((Some(node), _)) = self.uac.unlock.waiting.pop_front() {
                self.unlock_says(&node, answer);
            }
            return;
        }
        self.uac.unlock.open = matches!(said, Heard::Open);
        // Só ao fechar: o que se entregou a seguir a abrir já é deste canal.
        let lost = if self.uac.unlock.open { VecDeque::new() } else { std::mem::take(&mut self.uac.unlock.waiting) };
        for (node, pin) in lost {
            if let Some(node) = node.filter(|_| !pin) {
                self.unlock_says(&node, vec![]);
            }
        }
        self.tell_unseen();
    }

    /// A resposta que ainda vier já não é para ele, mesmo que volte a entrar.
    pub(in crate::hub) fn unlock_left(&mut self, node: &str) {
        for (of, _) in &mut self.uac.unlock.waiting {
            of.take_if(|of| of == node);
        }
    }

    fn unlock_says(&self, node: &str, message: Vec<u8>) {
        #[cfg(test)]
        TOLD.with_borrow_mut(|all| all.push((node.into(), message.clone())));
        if let Some(peer) = self.peers.get(node) {
            peer.links.send(UNLOCK_TOLD, message);
        }
    }

    fn may_open(&self, node: &str) -> bool {
        Abilities::MINE.unlocks && !self.session.locks.held(node) && self.peers.get(node).is_some_and(Peer::may_open_this)
    }
}

impl Peer {
    /// Projeta este ecrã, pode controlá-lo, está na rede local, e a chave dele foi autorizada a isto à frente deste computador.
    fn may_open_this(&self) -> bool {
        self.showing.is_some() && !self.windowed && !self.monitor && self.node.drives_me() && self.reaches() && self.trust.theirs.is_some_and(|key| knows(&key))
    }
}

fn knows(key: &PublicKey) -> bool {
    #[cfg(all(windows, not(test)))]
    return crate::input::unlocks(key);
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
    return crate::input::unlock_forward(message);
    #[cfg(test)]
    return HELPER.get() && {
        super::ASKED.with_borrow_mut(|all| all.push(message));
        true
    };
    #[cfg(all(not(windows), not(test)))]
    {
        drop(message);
        false
    }
}

// O que os testes veem dizer a quem controla, e se há ajudante.
#[cfg(test)]
thread_local! {
    pub static HELPER: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    pub static TOLD: std::cell::RefCell<Vec<(String, Vec<u8>)>> = const { std::cell::RefCell::new(vec![]) };
}
