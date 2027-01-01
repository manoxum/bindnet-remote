//! Cada gesto de quem controla, traduzido no que a sessão do sistema sabe fazer.
use std::time::Duration;

use anyhow::{Context, Result};

use super::super::monitors;
use super::super::session::Gesture;
use super::{Host, entrance};
use crate::clipboard::linux;
use crate::input::edge::{Area, fence};
use crate::input::{Act, keys};
use crate::wire::messages::Monitor;

const PASTED: Duration = Duration::from_millis(150);
const VERTICAL: i32 = 0;
const HORIZONTAL: i32 = 1;

impl Host {
    pub async fn act(&self, act: Act) -> Result<()> {
        let desktop = self.desktop()?;
        if let Act::Motion(..) | Act::Point(..) | Act::Enter(..) | Act::EnterScreen(..) = act {
            crate::appwindow::linux::pointer(true);
        }
        match act {
            Act::Motion(dx, dy) => {
                let (dx, dy) = fence::motion(dx.into(), dy.into());
                desktop.send(Gesture::Motion(dx, dy)).await?;
            }
            Act::Button(code, down) => {
                crate::appwindow::linux::remote_button(code, down);
                desktop.send(Gesture::Button(code.into(), down)).await?;
            }
            Act::Key(code, down) => desktop.send(Gesture::Key(code.into(), down)).await?,
            Act::Scroll(dx, dy) if dx % 120 == 0 && dy % 120 == 0 => {
                for (axis, steps) in [(VERTICAL, dy / 120), (HORIZONTAL, dx / 120)] {
                    if steps != 0 {
                        desktop.send(Gesture::Steps(axis, steps)).await?;
                    }
                }
            }
            Act::Scroll(dx, dy) => desktop.send(Gesture::Scroll(f64::from(dx) / 8.0, f64::from(dy) / 8.0)).await?,
            Act::Point(x, y) => {
                let (x, y) = fence::point(x, y);
                let shared = desktop.shared().context("a partilha do ecrã não foi autorizada")?;
                desktop.send(Gesture::Point(x * shared.width, y * shared.height)).await?;
            }
            Act::Text(text) if text.chars().all(on_every_keyboard) => {
                for symbol in text.chars().filter_map(keysym) {
                    for down in [true, false] {
                        desktop.send(Gesture::Keysym(symbol, down)).await?;
                    }
                }
            }
            Act::Text(text) => {
                let before = linux::lend(&text).await;
                for (code, down) in [(keys::LEFT_SHIFT, true), (keys::INSERT, true), (keys::INSERT, false), (keys::LEFT_SHIFT, false)] {
                    desktop.send(Gesture::Key(code.into(), down)).await?;
                }
                // Tempo para o programa ler, antes de repor o que a pessoa tinha copiado.
                tokio::time::sleep(PASTED).await;
                before.give_back().await;
            }
            Act::Enter(side, at) => {
                let all = monitors().await;
                let whole = Area::around(all.iter().map(Monitor::area)).unwrap_or(Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 });
                let (x, y) = fence::landing(whole, side, at);
                // Com vários, vai-se ao monitor em que cai: o canto do conjunto pode ser um vazio.
                let on = all.iter().position(|monitor| monitor.area().holds(x, y)).filter(|_| all.len() > 1);
                let (steps, (x, y)) = match on {
                    Some(index) => {
                        let (area, along) = (all[index].area(), all[index].area().along(side, x, y));
                        (entrance::screen(&all, index, side, along), area.inside(side, along))
                    }
                    None => (entrance::whole(side, at, whole.width, whole.height), (x, y)),
                };
                for (dx, dy) in steps {
                    desktop.send(Gesture::Motion(dx, dy)).await?;
                }
                fence::entered(x, y);
            }
            Act::EnterScreen(index, side, at) => {
                let all = monitors().await;
                for (dx, dy) in entrance::screen(&all, index.into(), side, at) {
                    desktop.send(Gesture::Motion(dx, dy)).await?;
                }
                if let Some(monitor) = all.get(usize::from(index)) {
                    let (x, y) = monitor.area().inside(side, at);
                    fence::entered(x, y);
                }
            }
        }
        Ok(())
    }
}

/// O sistema só escreve os símbolos que o teclado escolhido tem; acentos e outros alfabetos
/// têm de ser colados, e estes sinais são teclas mortas em vários teclados.
fn on_every_keyboard(symbol: char) -> bool {
    symbol.is_ascii() && !"~^`'\"".contains(symbol)
}

/// Símbolo X11 de um carácter.
fn keysym(symbol: char) -> Option<i32> {
    Some(match symbol {
        '\n' | '\r' => 0xFF0D,
        '\t' => 0xFF09,
        '\u{8}' => 0xFF08,
        ' '..='~' | '\u{a0}'..='\u{ff}' => symbol as i32,
        _ if symbol.is_control() => return None,
        _ => 0x0100_0000 | symbol as i32,
    })
}
