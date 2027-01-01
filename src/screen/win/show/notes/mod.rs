//! Os avisos por cima da imagem: o que o agente diz e a falta dela. De cada vez vê-se um, o mais urgente.
use std::time::Instant;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::link::Link;
use card::{Card, Kind};
use wall::Wall;

mod buttons;
mod card;
mod paint;
mod told;
pub mod wall;

pub use card::REFUSE;

const LATE: &str = "Ainda sem imagem do outro computador. Veja se ele está ligado e se está a pedir autorização no ecrã dele.";
const STOPPED: &str = "A imagem parou. A tentar de novo…";

const LATE_TIMER: usize = 10;
const TEXT_TIMER: usize = 11;
const HINT_TIMER: usize = 12;
const WALL_TIMER: usize = 13;
const WALL_READY_TIMER: usize = 14;
/// Sem imagem durante isto, diz-se; e quanto dura a explicação de como sair.
const LATE_AFTER: u32 = 5000;
const HINT: u32 = 10_000;

pub struct Notes {
    window: HWND,
    since: Instant,
    card: Card,
    /// Segundos que faltam, com a ligação caída.
    countdown: u32,
    wall: Wall,
    text: String,
    hint: String,
    /// Nenhuma imagem ao fim de um tempo; `any`: já houve alguma.
    late: bool,
    any: bool,
    stopped: bool,
}

impl Notes {
    pub fn new(window: HWND, title: &str, area: (i32, i32, i32, i32)) -> Notes {
        let notes = Notes {
            window,
            since: Instant::now(),
            card: Card::new(window, area),
            countdown: 0,
            wall: Wall::new(title),
            text: String::new(),
            hint: String::new(),
            late: false,
            any: false,
            stopped: false,
        };
        notes.start(LATE_TIMER, LATE_AFTER);
        notes
    }

    fn start(&self, timer: usize, millis: u32) {
        // SAFETY: a janela é deste fio; o mesmo número recomeça a espera.
        unsafe { SetTimer(self.window, timer, millis, None) };
    }

    fn stop(&self, timer: usize) {
        // SAFETY: a janela é deste fio; parar um relógio que não existe não faz nada.
        unsafe { KillTimer(self.window, timer) };
    }

    pub fn cover(&mut self, area: (i32, i32, i32, i32)) {
        self.card.cover(area);
        self.card.show(self.now());
    }

    /// O mais urgente que há para dizer.
    fn now(&self) -> Option<Kind> {
        let bar = |text: &str| Some(Kind::Bar(text.into()));
        match () {
            () if self.countdown > 0 => Some(Kind::Countdown(self.countdown)),
            () if self.wall.open => Some(Kind::Wall(self.wall.clone())),
            () if !self.text.is_empty() => bar(&self.text),
            () if self.stopped => bar(STOPPED),
            () if !self.hint.is_empty() => bar(&self.hint),
            () if self.late => bar(LATE),
            () => None,
        }
    }

    /// Chegou uma imagem.
    pub fn seen(&mut self) {
        if !self.any {
            self.any = true;
            self.stop(LATE_TIMER);
            eprintln!("visor: primeira imagem no ecrã ao fim de {:.2} s", self.since.elapsed().as_secs_f32());
        }
        if self.late || self.stopped || self.countdown > 0 {
            (self.late, self.stopped, self.countdown) = (false, false, 0);
            self.card.show(self.now());
        }
    }

    pub fn stopped(&mut self) {
        self.stopped = true;
        self.card.show(self.now());
    }

    pub fn timer(&mut self, timer: usize, link: &Link) {
        self.stop(timer);
        match timer {
            LATE_TIMER => self.late = !self.any,
            TEXT_TIMER => self.text.clear(),
            HINT_TIMER => self.hint.clear(),
            WALL_TIMER => self.unseen(0, link),
            WALL_READY_TIMER => self.may_press(),
            _ => return,
        }
        self.card.show(self.now());
    }
}
