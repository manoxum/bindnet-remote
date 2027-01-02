//! O lado de quem controla: confere a oferta com a identidade que fixou ao ligar, decifra a imagem e assina as respostas.
//! Até se poder ligar, nenhum computador diz `shows_uac`, e a oferta recusa-se.
use std::path::Path;
use std::time::{Duration, Instant};

use bindnet_uac::view::{Board, Channel, HELLO_SIZE, Seen, view};
use bindnet_uac::{CHALLENGE_SIZE, Refused};

use crate::hub::uac::keys;
use crate::hub::{Hub, Peer};
use crate::wire::frames::UAC_ANSWER;
use crate::wire::messages::Abilities;
use crate::wire::pane::Pane;

/// Um sinal por cada mensagem recebida, mas não mais do que isto.
const BEAT: Duration = Duration::from_millis(150);

pub struct Viewing {
    channel: Channel,
    pub(super) board: Board,
    said: Instant,
    pub(super) began: Instant,
    pub(super) challenge: Vec<u8>,
    pub(super) word: String,
    /// A pessoa respondeu e ainda não se sabe o que deu.
    pub(super) answered: bool,
}

impl Viewing {
    fn start(dir: &Path, node: &str, offer: &[u8]) -> Result<(Vec<u8>, Self), Refused> {
        let (challenge, offer) = offer.split_at_checked(CHALLENGE_SIZE).ok_or(Refused::Malformed)?;
        let pinned = keys::pinned(dir, node).ok_or(Refused::Closed)?;
        let word = keys::word(dir, node).ok_or(Refused::Closed)?;
        let identity = keys::identity(dir, node).ok_or(Refused::Closed)?;
        let now = Instant::now();
        let (answer, channel) = view(&identity, &pinned, challenge, offer, now)?;
        Ok((answer, Self { channel, board: Board::default(), said: now, began: now, challenge: challenge.into(), word, answered: false }))
    }

    fn hear(&mut self, message: &[u8]) -> Result<Seen, Refused> {
        let content = self.channel.open(message, Instant::now())?;
        self.board.take(&content)
    }

    /// O pedido, se já chegou inteiro.
    #[cfg(test)]
    pub fn picture(&self) -> Option<&bindnet_uac::view::Picture> {
        self.board.picture()
    }
}

impl Hub {
    /// Do Windows que controlamos; vazio: acabou.
    pub(in crate::hub) fn node_uac_view(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        if data.is_empty() {
            peer.view_gone(false);
        } else if data.len() == CHALLENGE_SIZE + HELLO_SIZE {
            peer.view_gone(false);
            // Sem janela que o mostre, ou deixado para responder lá, não se responde: fica o aviso de sempre.
            let shows = Abilities::MINE.shows_uac && peer.shows_prompts() && !peer.stopped && !peer.gated() && !peer.left_there(&data[..CHALLENGE_SIZE]);
            let started = if shows { Viewing::start(&self.dir, node, data) } else { Err(Refused::Closed) };
            let answer = match started {
                Ok((answer, mut viewing)) => {
                    viewing.began = peer.began(&viewing.challenge);
                    peer.view = Some(Box::new(viewing));
                    answer
                }
                Err(why) => {
                    if why == Refused::Identity {
                        peer.pane(&Pane::Identity);
                    }
                    if why != Refused::Closed {
                        eprintln!("ver um UAC na projeção: oferta recusada ({why:?})");
                    }
                    vec![]
                }
            };
            peer.links.send(UAC_ANSWER, answer);
        } else {
            peer.hear_view(data);
        }
    }
}

impl Peer {
    fn hear_view(&mut self, data: &[u8]) {
        let Some(viewing) = self.view.as_mut() else { return };
        match viewing.hear(data) {
            Ok(Seen::Over) => self.view_gone(true),
            Ok(seen) => {
                self.show_seen(&seen);
                let Some(viewing) = self.view.as_ref() else { return };
                if viewing.said.elapsed() >= BEAT {
                    self.say_view(&[]);
                }
            }
            Err(why) => {
                eprintln!("ver um UAC na projeção: conversa cortada ({why:?})");
                self.leave_view();
            }
        }
    }

    pub(super) fn say_view(&mut self, content: &[u8]) {
        let Some(viewing) = self.view.as_mut() else { return };
        let now = Instant::now();
        match viewing.channel.seal(content, now) {
            Ok(message) => {
                viewing.said = now;
                self.links.send(UAC_ANSWER, message);
            }
            Err(_) => self.leave_view(),
        }
    }

    /// Larga a imagem e diz que já não se está a ver.
    pub(super) fn leave_view(&mut self) {
        if self.view.is_some() {
            self.view_gone(false);
            self.links.send(UAC_ANSWER, vec![]);
        }
    }

    /// Fechou a janela, ou há demasiado tempo sem sinal do ajudante.
    pub(super) fn view_alive(&mut self) {
        let fine = self.view.as_ref().is_none_or(|viewing| viewing.channel.alive(Instant::now()).is_ok());
        if !fine || !self.shows_prompts() || self.stopped || self.gated() {
            self.leave_view();
        }
    }
}
