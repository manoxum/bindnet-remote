//! No Windows: a pessoa aceitou aqui, e o processo elevado trata da parte dele. O agente só transporta; não sabe o
//! código nem decide nada.
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use super::super::retire::record;
use super::{LASTS, LEFT, PROMISE, REPLY, RESULT, REVEAL, line, say};
use crate::hub::{Event, Hub, Peer, Task};

#[derive(Default)]
pub struct Admitting {
    here: Option<Admit>,
    /// O número da última conversa: o que ainda vinha de outra não conta.
    turn: u64,
    /// Quantas vezes se aceitou começar: só depois de isto mudar é que o programa pede a elevação.
    accepted: u64,
}

struct Admit {
    node: String,
    since: Instant,
    /// O canal do processo elevado, e quem o lê. Largá-los fecha-o.
    line: Option<(UnboundedSender<Vec<u8>>, Task)>,
    revealed: bool,
    /// O que já chegou dele: a resposta, e depois o resultado.
    heard: u8,
}

impl Peer {
    /// Controla este Windows e pode passar a ver os pedidos dele.
    pub(in crate::hub::uac) fn can_admit(&self) -> bool {
        self.can_enrol() && self.node.drives_me() && self.trust.theirs.is_some()
    }
}

impl Hub {
    /// A pessoa daqui escolheu deixar esse nó. Falta o UAC verdadeiro, que quem chama abre.
    pub(in crate::hub) fn uac_admit(&mut self, node: &str) {
        self.uac_admit_end();
        if !self.session.locks.held(node) && self.peers.get(node).is_some_and(Peer::can_admit) {
            self.uac.enrol.admits.here = Some(Admit { node: node.into(), since: Instant::now(), line: None, revealed: false, heard: 0 });
            self.uac.enrol.admits.accepted += 1;
            self.uac_admit_open();
        }
        self.tell(false);
    }

    /// Com a promessa e a vontade das duas pessoas, procura o processo elevado.
    fn uac_admit_open(&mut self) {
        let enrol = &mut self.uac.enrol;
        let Some(here) = enrol.admits.here.as_mut().filter(|here| here.line.is_none()) else { return };
        let Some((promise, _)) = enrol.promised.remove(&here.node) else { return };
        enrol.admits.turn += 1;
        let (turn, events) = (enrol.admits.turn, self.events.clone());
        let left = LASTS.saturating_sub(here.since.elapsed());
        here.line = Some(line::enrol_open(left, move |message| _ = events.send(Event::UacEnrol(turn, message))));
        if let Some((line, _)) = &here.line {
            let _ = line.send(promise);
        }
    }

    pub(super) fn uac_promised(&mut self, node: &str, kind: u8, data: &[u8]) {
        if self.session.locks.held(node) || !self.peers.get(node).is_some_and(Peer::can_admit) {
            return;
        }
        let here = self.uac.enrol.admits.here.as_mut().filter(|here| here.node == node);
        match (kind, here) {
            (REVEAL, Some(here)) if here.heard == 1 && !here.revealed => {
                // Antes de a pessoa escrever o código: sem isto guardado, não se sabia depois o que retirar.
                let noted = data.first_chunk::<32>().is_some_and(|viewer| record(&self.dir, node, &self.peers[node].node.key, viewer));
                if !noted {
                    return self.uac_admit_end();
                }
                here.revealed = true;
                if let Some((line, _)) = &here.line {
                    let _ = line.send(data.to_vec());
                }
            }
            (PROMISE, here) if data.len() == 32 => {
                // A meio de outra: essa acabou, e esta precisa de outro gesto aqui.
                let busy = here.is_some_and(|here| here.line.is_some());
                if busy {
                    self.uac_admit_end();
                }
                self.uac.enrol.promised.insert(node.into(), (data.into(), Instant::now()));
                self.uac_admit_open();
                self.tell(false);
            }
            (LEFT, _) => self.uac_admit_lost(node),
            _ => {}
        }
    }

    /// Do processo elevado; vazio: fechou.
    pub(in crate::hub) fn uac_enrol_here(&mut self, turn: u64, message: &[u8]) {
        let admits = &mut self.uac.enrol.admits;
        let Some(here) = admits.here.as_mut().filter(|_| admits.turn == turn) else { return };
        let peer = self.peers.get(&here.node);
        if message.is_empty() {
            if let Some(peer) = peer {
                say(peer, LEFT, &[]);
            }
            admits.here = None;
            return self.tell(false);
        }
        here.heard = here.heard.saturating_add(1);
        let kind = match here.heard {
            1 => REPLY,
            2 if here.revealed => RESULT,
            _ => return,
        };
        if let Some(peer) = peer {
            say(peer, kind, message);
        }
        if kind == RESULT && message != [0] {
            let node = here.node.clone();
            self.uac_given_anew(&node);
        }
    }

    pub(super) fn uac_admit_lost(&mut self, node: &str) {
        self.uac.enrol.promised.remove(node);
        if self.uac.enrol.admits.here.as_ref().is_some_and(|here| here.node == node && here.line.is_some()) {
            self.uac.enrol.admits.here = None;
            self.tell(false);
        }
    }

    pub(super) fn uac_admit_tick(&mut self) {
        if self.uac.enrol.admits.here.as_ref().is_some_and(|here| here.since.elapsed() >= LASTS) {
            self.uac_admit_end();
        }
    }

    fn uac_admit_end(&mut self) {
        if let Some(here) = self.uac.enrol.admits.here.take()
            && let Some(peer) = self.peers.get(&here.node).filter(|_| here.line.is_some())
        {
            say(peer, LEFT, &[]);
        }
    }

    pub(super) fn uac_accepted(&self) -> u64 {
        self.uac.enrol.admits.accepted
    }

    pub(super) fn uac_admitting(&self, node: &str) -> Option<bool> {
        self.uac.enrol.admits.here.as_ref().filter(|here| here.node == node).map(|here| here.line.is_some())
    }
}
