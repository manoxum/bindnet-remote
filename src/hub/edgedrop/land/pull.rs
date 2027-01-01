//! O que este rato fez dentro da janela que mostra outro computador: só serve para saber se acabou de
//! largar um arrasto junto a uma borda.
use std::time::Duration;

use tokio::time::Instant;

use crate::input::keys;
use crate::wire::frames::{BUTTON, LEAVE, POINTER, Side, read_code, read_pointer};

/// Entre largar e o nó o dizer.
const FRESH: Duration = Duration::from_secs(5);
/// Menos do que isto, em parte do ecrã, foi um clique.
const DRAGGED: f64 = 0.01;
/// Até onde, a partir da borda, pode chegar a porta (num ecrã pequeno ela é uma parte grande dele).
const NEAR: f64 = 0.25;

#[derive(Default)]
pub(super) struct Pull {
    at: (f64, f64),
    pressed: Option<(f64, f64)>,
    dropped: Option<((f64, f64), Instant)>,
}

impl Pull {
    pub fn follow(&mut self, kind: u8, data: &[u8]) {
        match kind {
            POINTER => {
                if let Some((x, y)) = read_pointer(data) {
                    self.at = (f64::from(x) / 65535.0, f64::from(y) / 65535.0);
                }
            }
            BUTTON => match read_code(data) {
                Some((code, true)) if primary(code) => (self.pressed, self.dropped) = (Some(self.at), None),
                Some((code, false)) if primary(code) => {
                    let far = |from: (f64, f64)| (from.0 - self.at.0).abs().max((from.1 - self.at.1).abs()) > DRAGGED;
                    self.dropped = self.pressed.take().filter(|from| far(*from)).map(|_| (self.at, Instant::now()));
                }
                _ => {}
            },
            LEAVE => self.pressed = None,
            _ => {}
        }
    }

    /// Largou-se agora um arrasto junto a esse lado? Vale uma vez.
    pub fn dropped_at(&mut self, side: Side) -> bool {
        let Some(((x, y), since)) = self.dropped.take() else { return false };
        let depth = match side {
            Side::Left => x,
            Side::Right => 1.0 - x,
            Side::Top => y,
            Side::Bottom => 1.0 - y,
        };
        depth <= NEAR && since.elapsed() < FRESH
    }
}

fn primary(code: u16) -> bool {
    code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1
}
