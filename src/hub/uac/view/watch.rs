//! O lado de quem controla: confere a oferta com a identidade que fixou ao ligar, decifra a imagem e assina as respostas.
//! Falta a janela que o mostre; até lá nenhum computador diz `shows_uac`, e a oferta recusa-se.
use std::path::Path;
use std::time::{Duration, Instant};

use bindnet_uac::view::{Board, Channel, HELLO_SIZE, Reply, Seen, view};
use bindnet_uac::{CHALLENGE_SIZE, Refused};

use crate::hub::uac::keys;
use crate::hub::{Hub, Peer};
use crate::wire::frames::UAC_ANSWER;
use crate::wire::messages::Abilities;

/// Um sinal por cada mensagem recebida, mas não mais do que isto.
const BEAT: Duration = Duration::from_millis(150);

pub struct Viewing {
    channel: Channel,
    board: Board,
    said: Instant,
}

impl Viewing {
    fn start(dir: &Path, node: &str, offer: &[u8]) -> Result<(Vec<u8>, Self), Refused> {
        let (challenge, offer) = offer.split_at_checked(CHALLENGE_SIZE).ok_or(Refused::Malformed)?;
        let pinned = keys::pinned(dir, node).ok_or(Refused::Identity)?;
        let identity = keys::identity(dir, node).ok_or(Refused::Identity)?;
        let now = Instant::now();
        let (answer, channel) = view(&identity, &pinned, challenge, offer, now)?;
        Ok((answer, Self { channel, board: Board::default(), said: now }))
    }

    fn hear(&mut self, message: &[u8]) -> Result<Seen, Refused> {
        let content = self.channel.open(message, Instant::now())?;
        self.board.take(&content)
    }

    /// O pedido, se já chegou inteiro.
    #[cfg_attr(not(test), expect(dead_code, reason = "é a janela que o vai mostrar"))]
    pub fn picture(&self) -> Option<&bindnet_uac::view::Picture> {
        self.board.picture()
    }
}

impl Hub {
    /// Do Windows que controlamos; vazio: acabou.
    pub(in crate::hub) fn node_uac_view(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        if data.is_empty() {
            peer.view = None;
        } else if data.len() == CHALLENGE_SIZE + HELLO_SIZE {
            peer.view = None;
            // Sem janela aberta não se responde: fica o aviso de sempre.
            let shows = Abilities::MINE.shows_uac && peer.window.is_some() && !peer.frameless;
            let started = if shows { Viewing::start(&self.dir, node, data) } else { Err(Refused::Closed) };
            let answer = match started {
                Ok((answer, viewing)) => {
                    peer.view = Some(Box::new(viewing));
                    answer
                }
                Err(why) => {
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
            Ok(Seen::Over) => self.view = None,
            Ok(_) => {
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

    fn say_view(&mut self, content: &[u8]) {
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

    /// O que a pessoa fez no pedido, com o número da imagem que tinha à frente.
    #[cfg_attr(not(test), expect(dead_code, reason = "é a janela que o vai dizer"))]
    pub fn reply_view(&mut self, reply: Reply) {
        self.say_view(&reply.write());
    }

    /// Larga a imagem e diz que já não se está a ver.
    fn leave_view(&mut self) {
        if self.view.take().is_some() {
            self.links.send(UAC_ANSWER, vec![]);
        }
    }

    /// Fechou a janela, ou há demasiado tempo sem sinal do ajudante.
    pub(super) fn view_alive(&mut self) {
        let fine = self.view.as_ref().is_none_or(|viewing| viewing.channel.alive(Instant::now()).is_ok());
        if !fine || self.window.is_none() || self.frameless {
            self.leave_view();
        }
    }
}
