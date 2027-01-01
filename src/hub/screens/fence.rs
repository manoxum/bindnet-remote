//! Até onde anda aqui o rato de outro nó: só pelos ecrãs que ele tem na sua grelha.
use std::collections::BTreeMap;

use crate::hub::Peer;
use crate::input::edge::{Area, fence};
use crate::wire::frames::{ENTER, MOTION, POINTER, read_enter};
use crate::wire::messages::Monitor;

/// De quem é a cerca posta agora, e por que monitor entrou (`None`: não entrou, só mexe).
pub(in crate::hub) type Fenced = Option<(String, Option<Option<u8>>)>;

impl Monitor {
    pub fn area(&self) -> Area {
        Area { x: self.x.into(), y: self.y.into(), width: self.width.into(), height: self.height.into() }
    }
}

/// Entrou num monitor certo: é só esse. Entrou no conjunto: são todos, menos os que aqui mostram
/// outro nó; por esses passava a mexer num computador que não pôs na grelha. Quem mexe sem ter
/// entrado (o celular como rato) não tem mapa e anda por todos.
pub(in crate::hub) fn allowed(monitors: &[Monitor], projected: &BTreeMap<String, String>, entry: Option<Option<u8>>) -> Vec<Area> {
    if monitors.len() < 2 {
        return vec![];
    }
    let Some(screen) = entry else { return vec![] };
    if let Some(monitor) = screen.and_then(|index| monitors.get(usize::from(index))) {
        return vec![monitor.area()];
    }
    let open: Vec<Area> = monitors.iter().filter(|monitor| !projected.contains_key(&monitor.name)).map(Monitor::area).collect();
    // Sem nada vedado não há cerca: onde o sistema não diz a posição, contá-la só trazia enganos.
    if open.len() == monitors.len() { vec![] } else { open }
}

/// O tamanho que se diz a quem entra no conjunto: só o que lá pode andar. Com o monitor vedado dentro,
/// o outro lado contava píxeis que este rato não anda, e para sair tinha de empurrar em seco.
pub(in crate::hub) fn open_size(whole: (u32, u32), monitors: &[Monitor], projected: &BTreeMap<String, String>) -> (u32, u32) {
    if projected.is_empty() {
        return whole;
    }
    Area::around(allowed(monitors, projected, Some(None))).map_or(whole, |area| (area.width as u32, area.height as u32))
}

/// A cerca acompanha quem está a mexer. Só para gestos já aceites; sem mudança é só uma comparação.
pub(in crate::hub) fn follow(fenced: &mut Fenced, peer: &mut Peer, gesture: (u8, &[u8]), monitors: &[Monitor], projected: &BTreeMap<String, String>) {
    let (kind, data) = gesture;
    if kind == ENTER {
        (peer.entered, peer.screen) = (true, read_enter(data).and_then(|(_, _, screen)| screen));
    }
    let entry = peer.entered.then_some(peer.screen);
    let same = fenced.as_ref().is_some_and(|(node, before)| *node == peer.node.id && *before == entry);
    if same || !matches!(kind, ENTER | MOTION | POINTER) {
        return;
    }
    let main = monitors.iter().find(|monitor| monitor.primary).or(monitors.first()).map(Monitor::area);
    fence::set(allowed(monitors, projected, entry), main);
    *fenced = Some((peer.node.id.clone(), entry));
}
