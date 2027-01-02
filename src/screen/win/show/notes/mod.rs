//! Os avisos, na doca da base do monitor: o que o agente diz e a falta dela. De cada vez vê-se um, o mais urgente.
use std::sync::atomic::Ordering;
use std::time::Instant;

use windows_sys::Win32::Foundation::HWND;

use super::image::Size;
use super::link::Link;
use super::sound::MUTED;
use ask::Ask;
use company::Company;
use dock::{Area, Dock};
use scene::Scene;
use timing::*;
use veil::{Veil, darkens};
use wall::Wall;

mod ask;
mod base;
mod company;
mod dock;
mod draw;
mod layout;
mod scene;
#[cfg(test)]
mod tests;
mod timing;
mod told;
mod veil;
pub mod wall;

pub struct Notes {
    window: HWND,
    since: Instant,
    dock: Dock,
    veil: Veil,
    area: Area,
    room: Size,
    /// Segundos que faltam, com a ligação caída.
    countdown: u32,
    wall: Wall,
    ask: Ask,
    text: String,
    company: Company,
    /// A explicar como se sai; a dizer que a ligação voltou; e os comandos abertos.
    exit: bool,
    back: bool,
    deck: bool,
    /// O rato está encostado à base, à espera de que eles abram.
    touching: bool,
    /// Nenhuma imagem ao fim de um tempo; `any`: já houve alguma.
    late: bool,
    any: bool,
    stopped: bool,
}

impl Notes {
    pub fn new(window: HWND, title: &str, area: Area, room: Size) -> Notes {
        let notes = Notes {
            window,
            since: Instant::now(),
            dock: Dock::new(window),
            veil: Veil::new(window),
            area,
            room,
            countdown: 0,
            wall: Wall::new(title),
            ask: Ask::default(),
            text: String::new(),
            company: Company::default(),
            exit: false,
            back: false,
            deck: false,
            touching: false,
            late: false,
            any: false,
            stopped: false,
        };
        notes.start(LATE_TIMER, LATE_AFTER);
        notes
    }

    pub fn cover(&mut self, area: Area) {
        self.area = area;
        self.fit();
        self.show();
    }

    /// A imagem encolhe quando a doca sobe com um aviso; os comandos passam-lhe por cima.
    fn show(&self) {
        let scene = self.now();
        self.veil.show(scene.as_ref().is_some_and(darkens), self.area, self.dock.window);
        self.room.keep(self.dock.show(scene, self.area));
    }

    /// O mais urgente que há para dizer.
    fn now(&self) -> Option<Scene> {
        let found = match () {
            () if self.countdown > 0 => scene::countdown(self.countdown),
            () if self.ask.busy() => return self.ask.scene(self.wall.there(), Instant::now()),
            () if self.wall.open => scene::wall(&self.wall),
            () if !self.text.is_empty() => scene::told(&self.text),
            () if !self.company.busy.is_empty() => self.company.scene(),
            () if self.stopped => scene::stopped(),
            () if self.exit => scene::exit(),
            () if self.late => scene::late(),
            () if self.back => scene::back(self.wall.there()),
            () if self.deck => scene::deck(self.wall.there(), &self.company.line(), !MUTED.load(Ordering::Relaxed)),
            () => return None,
        };
        Some(found)
    }

    pub fn timer(&mut self, timer: usize, link: &Link) {
        self.stop(timer);
        match timer {
            LATE_TIMER => self.late = !self.any,
            TEXT_TIMER => self.text.clear(),
            BUSY_TIMER => self.company.busy.clear(),
            HINT_TIMER => self.exit = false,
            BACK_TIMER => self.back = false,
            BASE_TIMER => self.deck = self.touching,
            ASK_TIMER | ARM_TIMER => self.ask_timer(timer),
            WALL_TIMER => self.unseen(0, link),
            WALL_READY_TIMER => self.may_press(),
            _ => return,
        }
        self.show();
    }
}
