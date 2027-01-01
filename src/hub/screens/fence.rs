//! Até onde anda aqui o rato de outro nó: só pelos ecrãs que ele tem na sua grelha.
use crate::hub::Hub;
use crate::input::edge::{Area, fence};
use crate::wire::frames::read_enter;
use crate::wire::messages::Monitor;

impl Monitor {
    pub fn area(&self) -> Area {
        Area { x: self.x.into(), y: self.y.into(), width: self.width.into(), height: self.height.into() }
    }
}

impl Hub {
    /// Entrou num monitor certo: é só esse. Entrou no conjunto: são todos, menos os que aqui mostram
    /// outro nó; por esses passava a mexer num computador que não pôs na grelha. Vazio: sem limite.
    pub(in crate::hub) fn allowed(&self, enter: &[u8]) -> Vec<Area> {
        if self.monitors.len() < 2 {
            return vec![];
        }
        match read_enter(enter).and_then(|(_, _, screen)| screen) {
            Some(index) => self.monitors.get(usize::from(index)).map(Monitor::area).into_iter().collect(),
            None if self.projected.is_empty() => vec![],
            None => self.monitors.iter().filter(|monitor| !self.projected.contains_key(&monitor.name)).map(Monitor::area).collect(),
        }
    }

    pub(in crate::hub) fn fence_in(&self, enter: &[u8]) {
        fence::set(self.allowed(enter));
    }
}
