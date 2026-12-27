//! O árbitro com um relógio que só anda quando se manda.
mod sharing;
mod stress;
mod turns;

use crate::hub::crowd::arbiter::{Arbiter, Refusal};
use crate::input::Act::{self, Point};
use std::time::Duration;
use tokio::time::Instant;

const LEFT: u16 = 272;
const CTRL: u16 = 29;
const A: u16 = 30;

struct Table(Arbiter, Instant);

impl Table {
    fn new() -> Table {
        Table(Arbiter::default(), Instant::now())
    }

    fn act(&mut self, node: &str, act: Act) -> Vec<Act> {
        self.0.act(node, node != "old", act, self.1);
        std::mem::take(&mut self.0.done)
    }

    fn pass(&mut self, millis: u64) -> Vec<Act> {
        self.1 += Duration::from_millis(millis);
        self.0.tick(self.1);
        std::mem::take(&mut self.0.done)
    }

    fn refused(&mut self) -> Vec<(String, Refusal)> {
        std::mem::take(&mut self.0.refused)
    }
}

/// `a` e `b` já mexeram o rato: a partir daqui são dois.
fn two() -> Table {
    let mut table = Table::new();
    table.act("a", Point(0.1, 0.1));
    table.act("b", Point(0.9, 0.9));
    table
}
