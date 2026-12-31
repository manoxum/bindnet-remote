//! Os monitores deste computador na grelha: onde o rato os deixa e onde o sistema os põe.
use tokio::sync::mpsc::UnboundedSender;

mod exit;
mod project;
mod unseat;

pub use unseat::Unseated;

use super::peer::Task;
use super::{Event, Hub};
use crate::input::grid::{Cell, HOME};
use crate::input::span::Wanted;
use crate::input::{self, edge::Area};
use crate::ipc::{Cells, Node};
use crate::wire::frames::Side;
use crate::wire::messages::Monitor;

/// Sem os monitores virtuais (o ecrã externo de um nó, «Meta-0»): não são ecrãs deste computador.
pub(super) fn physical(monitors: Vec<Monitor>) -> Vec<Monitor> {
    monitors.into_iter().filter(|monitor| !monitor.name.starts_with("Meta-")).collect()
}

/// Onde a grelha quer o monitor extra de um nó.
pub(super) fn wanted(node: &Node, saved: &Cells) -> Wanted {
    let (cell, size) = ((node.monitor_x, node.monitor_y), (node.monitor_w, node.monitor_h));
    Wanted { side: Side::from_name(&node.monitor_side), cell, size, saved: saved.clone() }
}

/// O ladrilho do monitor mudou de célula, de lado ou de tamanho.
pub(super) fn moved(before: &Node, after: &Node) -> bool {
    let place = |node: &Node| (node.monitor_x, node.monitor_y, node.monitor_w, node.monitor_h, Side::from_name(&node.monitor_side));
    place(before) != place(after)
}

/// Um envio de imagem a um nó, que avisa quando acaba sozinho (falhou ou a captura parou).
pub(super) fn follow(events: &UnboundedSender<Event>, node: &str, work: impl Future<Output = ()> + Send + 'static) -> Task {
    let (events, node) = (events.clone(), node.to_string());
    Task::spawn(async move {
        work.await;
        let _ = events.send(Event::Shown { node, task: tokio::task::id() });
    })
}

impl Hub {
    /// Sem envio não há monitor: sem isto a borda ficava fechada até o programa ser reiniciado.
    pub fn view_ended(&mut self, node: &str, task: tokio::task::Id) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Um envio já substituído por outro não mexe no novo.
        if peer.showing.as_ref().is_some_and(|showing| showing.is(task)) {
            peer.showing = None;
            peer.links.watch(peer.window.is_some());
            // Sem imagem para mandar, a janela solta não pode ficar escondida.
            if peer.windowed {
                self.return_windows();
            }
            self.arrange();
        }
    }

    /// Muda de sítio o monitor que o nó já está a ver, sem recomeçar a imagem.
    pub fn move_monitor(&self, node: &str) {
        let Some(peer) = self.peers.get(node).filter(|peer| peer.is_my_monitor()) else { return };
        let (host, node, wanted) = (self.host.clone(), node.to_string(), wanted(&peer.node, &self.cells));
        tokio::spawn(async move { host.move_extension(&node, wanted).await });
    }

    /// Recalcula a célula de cada monitor e aplica-a ao piloto: para chamar depois de mudar
    /// `self.projected` sem mexer na disposição física dos monitores (isso é só o `lay_out`).
    pub(super) fn refresh_projected(&mut self) {
        let cells = derive(&self.monitors, &self.cells);
        self.apply_projected(&cells);
    }

    /// Diz ao piloto que célula de cada monitor está a projetar outro nó (`self.projected`,
    /// `hub/screens/project.rs`), pela ordem de `self.monitors`; coberto o único, fecham-se as bordas.
    pub(super) fn apply_projected(&mut self, cells: &[Cell]) {
        self.pilot.covered = self.monitors.len() == 1 && !self.projected.is_empty();
        self.pilot.projected = self
            .monitors
            .iter()
            .zip(cells.iter().copied())
            .filter(|_| self.monitors.len() > 1)
            .filter_map(|(monitor, cell)| self.projected.get(&monitor.name).map(|node| (cell, node.clone())))
            .collect();
    }

    /// O sistema mudou de ecrãs: volta a lê-los.
    pub fn refresh_monitors(&self) {
        let events = self.events.clone();
        tokio::spawn(async move { events.send(Event::Monitors(physical(input::monitors().await))) });
    }

    /// Diz ao piloto onde está cada monitor e, se foram arrumados no painel, aplica-o.
    pub fn lay_out(&mut self) {
        let separate = self.monitors.len() > 1 && !self.cells.is_empty();
        // Os ecrãs daqui contam em separado: num ladrilho largo importa por qual se entrou.
        let cells = derive(&self.monitors, &self.cells);
        self.pilot.home = self
            .monitors
            .iter()
            .zip(cells.clone())
            .filter(|_| self.monitors.len() > 1)
            .map(|(monitor, cell)| {
                let area = Area { x: monitor.x.into(), y: monitor.y.into(), width: monitor.width.into(), height: monitor.height.into() };
                (cell, area)
            })
            .collect();
        self.apply_projected(&cells);
        if separate {
            let cells = self.cells.clone();
            tokio::spawn(async move {
                if let Err(problem) = input::apply_layout(cells).await {
                    eprintln!("os ecrãs ficaram como o sistema os tinha: {problem:#}");
                }
            });
        }
    }
}

/// Célula de cada monitor: a gravada ou, como na grelha do painel, a que segue a ordem
/// do sistema à volta do principal.
fn derive(monitors: &[Monitor], saved: &Cells) -> Vec<Cell> {
    let Some(main) = monitors.iter().find(|monitor| monitor.primary).or_else(|| monitors.first()) else { return vec![] };
    let centre = |m: &Monitor| (i64::from(m.x) * 2 + i64::from(m.width), i64::from(m.y) * 2 + i64::from(m.height));
    let far = |at: &usize| (centre(&monitors[*at]).0 - centre(main).0).pow(2) + (centre(&monitors[*at]).1 - centre(main).1).pow(2);
    let mut taken: Vec<Cell> = saved.values().map(|spot| (spot.x, spot.y)).collect();
    let mut order: Vec<usize> = (0..monitors.len()).collect();
    order.sort_by_key(far);
    let mut cells = vec![HOME; monitors.len()];
    for at in order {
        let monitor = &monitors[at];
        cells[at] = match saved.get(&monitor.name) {
            Some(spot) => (spot.x, spot.y),
            None if monitor.name == main.name => HOME,
            None => {
                let (dx, dy) = (centre(monitor).0 - centre(main).0, centre(monitor).1 - centre(main).1);
                let sideways = dx.abs() * i64::from(main.height) >= dy.abs() * i64::from(main.width);
                let step = if sideways { (if dx < 0 { -1 } else { 1 }, 0) } else { (0, dy.signum()) };
                let mut cell = step;
                while taken.contains(&cell) {
                    cell = (cell.0 + step.0, cell.1 + step.1);
                }
                taken.push(cell);
                cell
            }
        };
    }
    cells
}
