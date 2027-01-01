//! Por onde vem a imagem de uma janela aberta aqui, e a latência dessa ligação.
use serde::Serialize;

use crate::hub::Peer;
use crate::link::{Link, Session};
use crate::wire::frames::PATH;
use crate::wire::messages::encode;

/// Como a pessoa lhe chama; o nome da placa de rede não lhe diz nada.
fn called(link: &Link) -> &'static str {
    match link.medium.kind {
        _ if link.is_hotspot() => "Hotspot",
        "usb" => "USB",
        "bluetooth" => "Bluetooth",
        "p2p" | "gateway" => "Internet",
        _ => "Rede local",
    }
}

#[derive(Serialize)]
struct Path {
    by: &'static str,
    /// Ida e volta, em milissegundos; falta enquanto não há medida.
    #[serde(skip_serializing_if = "Option::is_none")]
    ms: Option<u64>,
}

impl Peer {
    /// Só fala quando muda. Com o ecrã de lá parado não passa imagem nenhuma: vale o canal de antes.
    pub(in crate::hub) fn tell_path(&mut self) {
        let Some((window, screen)) = &self.window else { return };
        let before = self.path.as_ref().filter(|(told, ..)| told == window);
        let found = if self.by_adb().is_some() {
            ("USB", None)
        } else {
            let links = self.links.links();
            let bringing = links.iter().find(|link| link.carries().contains(&"image"));
            let same = || links.iter().find(|link| before.is_some_and(|(_, by, _)| *by == called(link)));
            let Some(link) = bringing.or_else(same).cloned().or_else(|| self.links.of(Session::Control)) else { return };
            (called(&link), link.measured().map(|rtt| (rtt.as_secs_f64() * 1000.0).round() as u64))
        };
        if before.is_some_and(|(_, by, ms)| (*by, *ms) == found) {
            return;
        }
        screen.send(PATH, &encode(&Path { by: found.0, ms: found.1 }));
        self.path = Some((*window, found.0, found.1));
    }
}
