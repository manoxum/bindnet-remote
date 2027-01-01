//! As portas enquanto há cá uma referência levada pelo rato de outro computador: não há botão nem
//! arrasto nenhum no sistema, e quem sabe o que está à volta é a grelha dele.
use crate::appwindow::doors::{self, Door};
use crate::hub::Hub;
use crate::hub::edgedrop::frame::read_ways;

impl Hub {
    pub(super) fn ways_arrived(&mut self, node: &str, data: &[u8]) {
        let ours = |batch: u32| self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.node == node && ghost.batch == batch && !ghost.local);
        let Some((_, screen, ways)) = read_ways(data).filter(|found| ours(found.0)) else { return };
        // Entrou num monitor certo: é a esse que as portas pertencem.
        let on = screen.and_then(|index| self.monitors.get(usize::from(index))).map(|monitor| monitor.area());
        doors::ways(ways.into_iter().map(|(side, name)| Door { side, name, on }).collect());
    }
}
