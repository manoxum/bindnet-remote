//! Num Linux controlado, o rato de quem entrou é injetado e nenhuma barreira o vê empurrar a borda de
//! volta. Conta-se aqui o caminho dele, com a mesma conta de quem controla; a arrastar, ao chegar à
//! borda por onde entrou pergunta-se à extensão pelo botão, e a faixa faz o resto.
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::Hub;
use crate::hub::screens::fence::open_size;
use crate::input::edge::Visit;
use crate::input::keys;
use crate::wire::frames::{ENTER, MOTION, Side, read_enter, read_motion};

/// Só se volta a perguntar com o botão largado, ou depois de se afastar da borda este tempo depois.
const AGAIN: Duration = Duration::from_secs(5);
const AWAY: f64 = 100.0;

pub struct Reach {
    door: Side,
    visit: Visit,
    width: f64,
    height: f64,
    asked: Option<Instant>,
}

impl Reach {
    pub fn enter(door: Side, at: f64, (width, height): (f64, f64)) -> Reach {
        Reach { door, visit: Visit::enter(door, width, height, at, 0.0), width, height, asked: None }
    }

    #[cfg(any(target_os = "linux", test))]
    fn in_door(&self) -> bool {
        let screen = crate::input::edge::Area { x: 0.0, y: 0.0, width: self.width, height: self.height };
        let (x, y) = self.visit.position();
        crate::input::edge::door::within(screen, self.door, x, y)
    }

    /// `true`: com o botão premido, acabou de empurrar para lá da borda de entrada.
    pub fn motion(&mut self, dx: f64, dy: f64, holding: bool) -> bool {
        let out = self.visit.step(dx, dy).is_some_and(|(side, _)| side == self.door);
        if !holding {
            self.asked = None;
            return false;
        }
        if let Some(at) = self.asked {
            let (x, y) = self.visit.position();
            let away = match self.door {
                Side::Left => x,
                Side::Right => self.width - x,
                Side::Top => y,
                Side::Bottom => self.height - y,
            };
            if away > AWAY && at.elapsed() > AGAIN {
                self.asked = None;
            }
            return false;
        }
        if out {
            self.asked = Some(Instant::now());
        }
        out
    }
}

impl Hub {
    /// Cada gesto de quem controla este computador; num movimento é só uma soma.
    pub(in crate::hub) fn reach_follows(&mut self, node: &str, kind: u8, data: &[u8]) {
        self.view_moves(node);
        if !matches!(kind, ENTER | MOTION) {
            return;
        }
        if kind == ENTER {
            let size = open_size(self.size, &self.monitors, &self.projected);
            let size = (f64::from(size.0), f64::from(size.1));
            // Num monitor à parte o tamanho é outro: aí não se conta.
            let enter = read_enter(data).filter(|enter| enter.2.is_none());
            self.carry.reach = enter.map(|(side, at, _)| (node.to_string(), Reach::enter(side, f64::from(at) / 65535.0, size)));
            return;
        }
        let Some((_, reach)) = self.carry.reach.as_mut().filter(|(from, _)| from == node) else { return };
        let Some((dx, dy)) = read_motion(data) else { return };
        let holding = self.peers.get(node).is_some_and(|peer| peer.node.drives_me() && peer.held.contains(&[keys::LEFT_BUTTON, keys::LEFT_BUTTON + 1]));
        if reach.motion(f64::from(dx), f64::from(dy), holding) {
            let side = reach.door;
            // O esqueleto parado aqui não tem botão nenhum no sistema para perguntar: o centro é que
            // sabe que o rato dele o leva premido. No Windows é o único aviso da borda para isto.
            if self.window_goes_back(node) {
                return;
            }
            // O resto, fora do GNOME, avisa-o o próprio sistema.
            if !cfg!(target_os = "linux") {
                return;
            }
            #[cfg(target_os = "linux")]
            if crate::appwindow::doors::file_drag()
                && let Some((_, reach)) = self.carry.reach.as_mut().filter(|(_, reach)| !reach.in_door())
            {
                reach.asked = None;
                return;
            }
            self.probe_edge(side);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entrou pela esquerda, pegou num ficheiro lá dentro e trouxe-o de volta à borda.
    #[tokio::test(start_paused = true)]
    async fn a_remote_drag_back_to_the_door_asks_once() {
        let mut reach = Reach::enter(Side::Left, 0.5, (1920.0, 1080.0));
        assert!(!reach.motion(-50.0, 0.0, false), "sem botão não há o que perguntar");
        assert!(!reach.motion(600.0, 0.0, true));
        assert!(!reach.motion(5000.0, 0.0, true), "a outra borda não é a de volta");
        assert!(reach.motion(-5000.0, 0.0, true));
        assert!(!reach.motion(-10.0, 0.0, true), "uma vez por arrasto");
        assert!(!reach.motion(300.0, 0.0, true));
        tokio::time::advance(AGAIN + Duration::from_secs(1)).await;
        assert!(!reach.motion(1.0, 0.0, true), "afastado há bastante: volta a armar-se");
        assert!(reach.motion(-1000.0, 0.0, true));
        assert!(!reach.motion(0.0, 0.0, false));
        assert!(reach.motion(-10.0, 0.0, true), "um arrasto novo");
    }
}
