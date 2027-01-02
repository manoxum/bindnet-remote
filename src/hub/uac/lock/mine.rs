//! O lado de quem controla. Uma conversa de cada vez: pede-se uma oferta, confere-se de quem é, e só então se deixa escrever; com o
//! PIN escrito pede-se outra, e ele sai cifrado para quem a assinou. Aqui nunca se tenta outra vez sozinho.
use std::time::Instant;

use bindnet_uac::lock::{Outcome, Pin, Request, Waiting, ask};
use bindnet_uac::{PublicKey, Refused};

use crate::hub::Hub;
use crate::hub::uac::keys;
use crate::wire::bolt::{Said, Told};
use crate::wire::frames::UNLOCK_PIN;

/// Em que ponto vai. Largá-lo apaga o PIN.
#[derive(Default)]
pub struct Bolt(pub(super) Step);

#[derive(Default)]
pub(super) enum Step {
    #[default]
    Idle,
    /// À espera de uma oferta; `true`: só para saber quantas tentativas restam, depois de uma que não se usou.
    Asking(Request, Instant, bool),
    /// Confirmado: a pessoa está a escrever.
    Typing,
    /// O PIN espera pela oferta que o leva.
    Sending(Request, Instant, Pin),
    /// O PIN saiu daqui.
    Sent(Waiting, Instant),
}

/// Quantas tentativas restam, se a oferta é desse Windows e deste pedido.
fn offered(request: &Request, pinned: &PublicKey, data: &[u8], now: Instant) -> Result<u8, Told> {
    // Não aceite: pode faltar a autorização, ou o canal do ajudante ainda não abriu. Daqui não se distingue.
    if data.is_empty() {
        return Err(Told::Silent);
    }
    match request.left(pinned, data, now) {
        Ok(0) => Err(Told::Spent),
        Ok(left) => Ok(left),
        Err(Refused::Identity) => Err(Told::Identity),
        Err(_) => Err(Told::Silent),
    }
}

impl Hub {
    /// Da janela.
    pub(in crate::hub) fn unlock_said(&mut self, node: &str, data: Vec<u8>) {
        let Some(said) = Said::read(data) else { return };
        let dir = self.dir.clone();
        let Some(peer) = self.peers.get_mut(node) else { return };
        if !peer.may_unlock() {
            return peer.unlock_tells(&Told::Silent);
        }
        match (std::mem::take(&mut peer.bolt.0), said) {
            // Com o PIN já fora daqui, só interessa saber como correu.
            (step @ Step::Sent(..), _) | (step @ (Step::Asking(..) | Step::Sending(..)), Said::Open) => peer.bolt.0 = step,
            (_, Said::Leave) => {}
            (_, Said::Open) => peer.ask_offer(&dir, false),
            (Step::Typing, Said::Typed(digits)) => match (peer.reaches(), Pin::typed(&digits), Request::new(Instant::now())) {
                (false, ..) => peer.unlock_tells(&Told::Far),
                (_, Some(pin), Some(request)) => {
                    peer.links.send(UNLOCK_PIN, request.message().to_vec());
                    peer.bolt.0 = Step::Sending(request, Instant::now(), pin);
                }
                // A janela só deixa enviar o que pode ser um PIN.
                _ => peer.unlock_tells(&Told::Silent),
            },
            // A conversa já tinha acabado aqui: este PIN não sai.
            (Step::Idle, Said::Typed(_)) => peer.unlock_tells(&Told::Silent),
            (step, Said::Typed(_)) => peer.bolt.0 = step,
        }
    }

    /// Do Windows; vazio: não aceite, o que não quer dizer que o PIN esteja errado.
    pub(in crate::hub) fn unlock_told(&mut self, node: &str, data: &[u8]) {
        let dir = self.dir.clone();
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.may_unlock()) else { return };
        let Some(pinned) = keys::pinned(&dir, node) else { return peer.bolt_gone() };
        let now = Instant::now();
        // Uma de um pedido anterior, que só agora chegou, não acaba este.
        if let Step::Asking(request, ..) | Step::Sending(request, ..) = &peer.bolt.0
            && !data.is_empty()
            && offered(request, &pinned, data, now) == Err(Told::Silent)
        {
            return;
        }
        match std::mem::take(&mut peer.bolt.0) {
            step @ (Step::Idle | Step::Typing) => peer.bolt.0 = step,
            Step::Asking(request, _, again) => match offered(&request, &pinned, data, now) {
                Ok(left) => {
                    let word = keys::word(&dir, node).unwrap_or_default();
                    peer.bolt.0 = Step::Typing;
                    peer.unlock_tells(&if again { Told::Untried(left) } else { Told::Confirmed(left, word) });
                }
                // O PIN anterior saiu daqui; só não se soube quantas restam.
                Err(Told::Silent) if again => peer.unlock_tells(&Told::Untried(0)),
                Err(why) => peer.unlock_tells(&why),
            },
            Step::Sending(request, _, pin) => {
                let sent = offered(&request, &pinned, data, now).and_then(|_| {
                    // A ligação pode ter passado para a internet entretanto: o PIN não sai daqui.
                    let identity = keys::identity(&dir, node).filter(|_| peer.reaches()).ok_or(Told::Far)?;
                    ask(&identity, &pinned, request, data, pin, now).map_err(|_| Told::Silent)
                });
                match sent {
                    Ok((message, waiting)) => {
                        peer.links.send(UNLOCK_PIN, message);
                        peer.bolt.0 = Step::Sent(waiting, now);
                    }
                    Err(why) => peer.unlock_tells(&why),
                }
            }
            // Nem isto vem assinado: o PIN já tinha saído daqui.
            Step::Sent(..) if data.is_empty() => peer.unlock_tells(&Told::Unknown),
            Step::Sent(waiting, _) => {
                let left = waiting.left();
                match waiting.read(data, now) {
                    Ok(Outcome::Opened) => peer.unlock_tells(&Told::Opened),
                    Ok(Outcome::Wrong) if left == 0 => peer.unlock_tells(&Told::Spent),
                    Ok(Outcome::Wrong) => {
                        peer.bolt.0 = Step::Typing;
                        peer.unlock_tells(&Told::Wrong(left));
                    }
                    Ok(Outcome::Untried) => peer.ask_offer(&dir, true),
                    Err(_) => peer.unlock_tells(&Told::Unknown),
                }
            }
        }
    }
}
