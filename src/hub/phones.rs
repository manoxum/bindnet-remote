use super::{Event, Hub};
use crate::phone::{Phone, lacks};
use crate::wire::frames::{BLIND, MAY_CONTROL};

impl Hub {
    /// Liga cada celular emparelhado ao seu aparelho adb. Com um só de cada, e do mesmo modelo, não
    /// é preciso escolher no painel.
    pub fn attach_phones(&mut self) {
        let wanted = |peer: &super::Peer| {
            let media = peer.links.agreed();
            let (control, display) = (media.control.has("usb"), media.display.has("usb"));
            peer.node.mobile && (peer.node.is_mine_to_control() && control || peer.node.shows_mine() && display)
        };
        let alone = self.peers.values().filter(|peer| wanted(peer)).count() == 1;
        let mut changed = vec![];
        for peer in self.peers.values_mut() {
            let chosen = match (wanted(peer), &peer.node.adb_serial) {
                (false, _) => None,
                (true, serial) if serial.is_empty() => {
                    self.devices.first().filter(|device| alone && self.devices.len() == 1 && is_of(&peer.node.name, &device.model))
                }
                (true, serial) => self.devices.iter().find(|device| device.serial == *serial),
            };
            if peer.phone.as_ref().map(|phone| &phone.serial) == chosen.map(|device| &device.serial) {
                continue;
            }
            if peer.by_adb().is_some() {
                changed.push(peer.node.id.clone());
            }
            peer.phone_screen = None;
            peer.phone_held.release();
            self.pilot.forget(&peer.node.id);
            peer.phone = chosen.map(|device| {
                let (node, events) = (peer.node.id.clone(), self.events.clone());
                Phone::attach(device.serial.clone(), move |screen| drop(events.send(Event::Phone { node: node.clone(), screen })))
            });
        }
        // Sem o cabo, a janela aberta continua pelo app.
        changed.iter().for_each(|node| self.view_again(node));
    }
}

/// O nome do celular leva o modelo (ver o app): outro aparelho no cabo, um tablet por exemplo, não é ele.
fn is_of(name: &str, model: &str) -> bool {
    // O adb troca os hífenes do modelo por espaços: só contam letras e algarismos.
    let plain = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    plain(name).contains(&plain(model))
}

impl super::Peer {
    /// Diz à janela aberta se o botão «Interagir» serve agora.
    pub fn tell_window(&self) {
        let Some((_, window)) = &self.window else { return };
        let why = match self.reachable() {
            _ if self.blocked => super::blocked::THERE,
            Some(_) => "",
            None if self.asks() => "Escreva primeiro o PIN pedido na janela.",
            None => lacks_of(self, false).unwrap_or("O outro nó não se está a deixar controlar agora."),
        };
        window.send(MAY_CONTROL, why.as_bytes());
        window.send(BLIND, &[self.by_adb().is_some().into()]);
        self.tell_bar();
    }
}

/// O que impede de controlar daqui um celular a que se chega, pelos serviços (`served`) ou pelo
/// controle. Pelo cabo não faltam as autorizações do app.
pub(super) fn lacks_of(peer: &super::Peer, served: bool) -> Option<&'static str> {
    let mine = peer.node.mobile && peer.node.is_mine_to_control() && peer.reachable().is_none();
    if mine && peer.asks() {
        return Some("O ecrã apagou-se ou bloqueou: abra «Ver ecrã» e escreva o PIN para voltar a entrar.");
    }
    (mine && (served || peer.connected())).then(|| lacks::text(peer.greeting.as_ref())).flatten()
}

/// Porque é que a janela recomeça a imagem, se for por não a conseguir mostrar.
pub(super) fn again(request: &[u8]) -> Option<String> {
    let request = serde_json::from_slice::<serde_json::Value>(request).ok()?;
    let why = request["why"].as_str().filter(|why| why.starts_with("erro") || *why == "atraso")?;
    // Vai para o registo: uma linha só e curta.
    Some(why.chars().filter(|letter| !letter.is_control()).take(160).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn another_device_on_the_cable_is_not_the_paired_phone() {
        assert!(super::is_of("TCL T774H", "T774H") && super::is_of("Xiaomi 2203129G", "2203129G"));
        assert!(!super::is_of("TCL T774H", "L211-EEA"));
        assert!(super::is_of("incar L211-EEA", "L211 EEA"));
    }
}
