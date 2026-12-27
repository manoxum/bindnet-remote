//! O que se está a usar com cada nó, para o histórico do painel. Lê-se uma vez por segundo, com o
//! resto do estado: no caminho dos gestos só se marca um valor, e a imagem não passa por aqui.
use super::Peer;
use crate::ipc::SessionUse;
use crate::link::{Carry, Session};
use crate::wire::frames::{BUTTON, KEY, POINTER, SCROLL, VIEW};
use crate::wire::messages::ViewRequest;

/// O que só se sabe quando acontece.
#[derive(Default)]
pub struct Usage {
    /// Ele pediu o som deste computador com a imagem.
    pub heard: bool,
    /// O que a janela aberta aqui pediu; sem pedido ainda não se vê nada.
    asked: Option<ViewRequest>,
    /// Na janela aberta aqui já se mexeu nele.
    steered: bool,
    /// O que passa pelo cabo USB (adb), que não é um canal como os outros.
    pub cable: Carry,
}

impl Usage {
    /// Abriu-se aqui uma janela nova com o ecrã dele.
    pub fn opened(&mut self) {
        (self.asked, self.steered) = (None, false);
    }

    /// O último pedido da janela aberta, para o repetir por outro caminho.
    pub fn view(&self) -> Option<ViewRequest> {
        self.asked
    }

    /// Uma mensagem dessa janela.
    pub fn window(&mut self, kind: u8, data: &[u8]) {
        match kind {
            POINTER | BUTTON | KEY | SCROLL => self.steered = true,
            VIEW => self.asked = serde_json::from_slice(data).ok(),
            _ => {}
        }
    }
}

impl Peer {
    /// Envia um gesto deste computador para ele.
    pub fn drive(&mut self, kind: u8, data: Vec<u8>) {
        match self.phone.as_ref().filter(|_| self.by_adb().is_some()) {
            Some(phone) => {
                self.usage.cable.mark(kind, &data);
                self.phone_held.read(kind, &data).into_iter().for_each(|act| drop(phone.acts.send(act)));
            }
            None => drop(self.links.send(kind, data)),
        }
    }
}

fn used(all: [(bool, &'static str); 4]) -> Vec<&'static str> {
    all.into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect()
}

/// As sessões em uso agora com este nó; `driving`: o rato daqui está nele.
pub(super) fn sessions(peer: &Peer, driving: bool) -> Vec<SessionUse> {
    let connected = peer.connected() || peer.by_adb().is_some();
    let files = peer.sending.values().any(super::peer::Task::running) || peer.receiver.busy();
    let seen = peer.usage.asked.filter(|_| connected && peer.window.is_some());
    let mine = seen.filter(|asked| !asked.extend);
    let shown = connected && peer.showing.is_some();
    let audio = |asked: Option<ViewRequest>| asked.is_some_and(|asked| asked.audio) && peer.by_adb().is_none();
    let steering = driving || mine.is_some() && peer.usage.steered;
    let steered = peer.is_controlling_me();
    let watched = shown && !peer.monitor;
    let medium = |session| match peer.links.of(session) {
        _ if peer.by_adb().is_some() => "usb",
        Some(link) => link.medium.kind,
        None => "",
    };
    let (control, display) = (medium(Session::Control), medium(Session::Display));
    let extended = seen.filter(|asked| asked.extend);
    let found = [
        (
            "control",
            "out",
            steering || mine.is_some(),
            used([(steering, "control"), (mine.is_some(), "image"), (audio(mine), "sound"), (files, "files")]),
            control,
        ),
        (
            "control",
            "in",
            steered || watched,
            used([(steered, "control"), (watched, "image"), (watched && peer.usage.heard, "sound"), (files, "files")]),
            control,
        ),
        ("display", "out", shown && peer.monitor, used([(false, ""), (true, "image"), (peer.usage.heard, "sound"), (files, "files")]), display),
        ("display", "in", extended.is_some(), used([(false, ""), (true, "image"), (audio(extended), "sound"), (files, "files")]), display),
    ];
    let live = found.into_iter().filter(|(_, _, on, ..)| *on);
    live.map(|(kind, direction, _, uses, medium)| SessionUse { kind, direction, uses, medium }).collect()
}
