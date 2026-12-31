//! Responder a um UAC de um Windows que o autorizou (docs/SoT/uac-control.md). No controlado só
//! se transporta: quem confere as assinaturas e injeta é o `bindnet-uac`, que corre como SYSTEM.
//! No controlador assinam-se só os gestos que passam pela borda, com o ecrã de lá à vista.
use std::path::Path;

use bindnet_uac::{Gesture, Key, Signer};

use super::{Hub, Peer};
use crate::wire::frames::{self, BUTTON, KEY, MOTION, SCROLL, UAC, UAC_GESTURE};
use crate::wire::messages::Greeting;

mod keys;

#[derive(Default)]
pub struct Uac {
    /// O desafio do ajudante deste computador enquanto o UAC está aberto; vazio se não está.
    here: Vec<u8>,
}

impl Hub {
    pub(super) fn uac_here(&mut self, challenge: Vec<u8>) {
        self.uac.here = challenge;
        let open = !self.uac.here.is_empty();
        // O fim diz-se a todos os que o controlam: quem saiu a meio não fica a assinar para nada.
        let told: Vec<String> = self.peers.iter().filter(|(_, peer)| !open || peer.entered || peer.is_controlling_me()).map(|(id, _)| id.clone()).collect();
        for node in told {
            self.send_uac(&node);
            // O que estava premido larga-se: no ecrã seguro só conta o que for assinado.
            if let Some(peer) = self.peers.get_mut(&node).filter(|_| open) {
                for act in peer.held.release() {
                    let _ = self.acts.send(act);
                }
            }
        }
    }

    /// Entrou com o UAC já aberto.
    pub(super) fn tell_uac(&mut self, node: &str) {
        if !self.uac.here.is_empty() {
            self.send_uac(node);
        }
    }

    fn send_uac(&mut self, node: &str) {
        let challenge = self.uac.here.clone();
        let signs = |peer: &&mut Peer| peer.node.controls_me() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.signs_uac);
        if let Some(peer) = self.peers.get_mut(node).filter(signs) {
            peer.links.send(UAC, challenge);
        }
    }

    pub(super) fn uac_gesture(&mut self, message: Vec<u8>) {
        #[cfg(windows)]
        crate::input::uac_forward(message);
        #[cfg(not(windows))]
        drop(message);
    }

    /// O nó que controlamos tem um UAC aberto, ou deixou de ter.
    pub(super) fn node_uac(&mut self, node: &str, challenge: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        peer.uac = keys::identity(&self.dir, node).and_then(|identity| Signer::answer(identity, challenge).ok()).map(Box::new);
    }
}

/// Apresentou-se: um UAC antigo já não vale, e um Windows que controlamos fica com uma chave
/// pronta a autorizar.
pub(super) fn met(dir: &Path, peer: &mut Peer, greeting: &Greeting) {
    peer.uac = None;
    if greeting.os == "windows" && peer.node.is_mine_to_control() {
        let _ = keys::identity(dir, &peer.node.id);
    }
}

/// O gesto de um UAC que corresponde a esta mensagem; o resto (letras, outras teclas) não vai.
fn gesture(kind: u8, data: &[u8]) -> Option<Gesture> {
    let small = |value: i32| value.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
    match kind {
        MOTION => frames::read_motion(data).map(|(x, y)| Gesture::Move(small(x.round() as i32), small(y.round() as i32))),
        SCROLL => frames::read_scroll(data).map(|(x, y)| Gesture::Wheel(small(x), small(y))),
        BUTTON => frames::read_code(data).and_then(|(code, down)| match code {
            272..=274 => Some(Gesture::Button((code - 272) as u8, down)),
            _ => None,
        }),
        KEY => frames::read_code(data).and_then(|(code, down)| {
            let key = match code {
                28 | 96 => Key::Enter,
                1 => Key::Escape,
                15 => Key::Tab,
                _ => return None,
            };
            Some(Gesture::Key(key, down))
        }),
        _ => None,
    }
}

impl Peer {
    /// Um gesto que passou pela borda: com um UAC aberto lá, vai assinado ou não vai.
    pub fn steer(&mut self, kind: u8, data: Vec<u8>) {
        let Some(signer) = self.uac.as_mut() else { return self.drive(kind, data) };
        if let Some(gesture) = gesture(kind, &data) {
            let message = signer.sign(gesture);
            self.links.send(UAC_GESTURE, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_mouse_and_three_keys_reach_a_uac() {
        assert_eq!(gesture(MOTION, &frames::motion(3.4, -2.0)), Some(Gesture::Move(3, -2)));
        assert_eq!(gesture(BUTTON, &frames::code(273, true)), Some(Gesture::Button(1, true)));
        assert_eq!(gesture(KEY, &frames::code(1, false)), Some(Gesture::Key(Key::Escape, false)));
        assert_eq!(gesture(KEY, &frames::code(30, true)), None);
        assert_eq!(gesture(BUTTON, &frames::code(275, true)), None);
    }
}
