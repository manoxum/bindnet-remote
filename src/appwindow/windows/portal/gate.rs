//! As portas no ecrã: quando aparecem, o realce, e as animações (entrar, pulsar, engolir, chegar).
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use super::paint::{Window, middle, outer};
use super::{FILE, detect, snap};
use crate::appwindow::doors::Door;
use crate::appwindow::log::note_as;
use crate::appwindow::windows::watch::{MOVING, button_down};
use crate::appwindow::windows::window::screen_at;
use crate::dropzone::Catch;
use crate::input::edge::{Area, door};
use crate::wire::frames::Side;

/// Passos de 30 ms de cada animação.
const ENTER: u32 = 8;
const SWALLOW: u32 = 9;
const ARRIVE: u32 = 36;

enum Phase {
    Open,
    Swallowed,
    Arriving,
}

struct Gate {
    side: Side,
    window: Window,
    phase: Phase,
    age: u32,
    hot: bool,
    /// Com um arrasto de ficheiros: o destino do tamanho do círculo, que vive com ele.
    catch: Option<Catch>,
}

#[derive(Default)]
pub struct Show {
    gates: Vec<Gate>,
    /// Já atravessou: até o botão subir não há outra porta.
    crossed: bool,
}

fn cursor() -> (f64, f64) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    (at.x.into(), at.y.into())
}

fn open(doors: &[Door], phase: fn() -> Phase, verb: &str) -> Vec<Gate> {
    let Some(screen) = screen_at(cursor()) else { return vec![] };
    let made = |Door { side, name, on }: &Door| {
        // Com monitor, foi a grelha que a pôs ali, mesmo que outro monitor esteja encostado.
        let middle = if on.is_some() { middle(screen, *side) } else { outer(screen, *side)? };
        // O destino regista-se antes de o círculo se ver.
        let files = matches!(phase(), Phase::Open) && FILE.load(Ordering::Relaxed);
        let catch = files.then(|| Catch::open(*side, screen)).flatten();
        Some(Gate { side: *side, window: Window::new(*side, middle, verb, name)?, phase: phase(), age: 0, hot: false, catch })
    };
    doors.iter().filter(|door| door.on.is_none_or(|on| on == screen)).filter_map(made).collect()
}

impl Show {
    /// `true`: já não há nada a fazer, o relógio pode parar.
    pub fn step(&mut self, doors: &[Door]) -> bool {
        let held = button_down();
        let moving = MOVING.load(Ordering::Relaxed) != 0;
        self.crossed &= held;
        if held && !self.crossed && !moving && !FILE.load(Ordering::Relaxed) && detect::dragging_files() {
            FILE.store(true, Ordering::Relaxed);
        }
        if !held {
            FILE.store(false, Ordering::Relaxed);
        }
        let dragging = held && !self.crossed && (moving || FILE.load(Ordering::Relaxed));
        if dragging && !self.gates.iter().any(|gate| matches!(gate.phase, Phase::Open | Phase::Swallowed)) {
            let verb = if super::BACK.load(Ordering::Relaxed) { "Voltar para" } else { "Enviar para" };
            self.gates.extend(open(doors, || Phase::Open, verb));
            note_as("borda", &format!("porta mostrada ({verb}): {} borda(s), {}", self.gates.len(), if moving { "janela" } else { "ficheiros" }));
        }
        let (x, y) = cursor();
        let screen = screen_at((x, y));
        let mut inside = false;
        self.gates.retain_mut(|gate| {
            gate.age += 1;
            let age = f64::from(gate.age);
            match gate.phase {
                Phase::Open => {
                    let hot = screen.is_some_and(|screen| door::within(screen, gate.side, x, y));
                    inside |= hot;
                    gate.hot = hot;
                    let entering = (age / f64::from(ENTER)).min(1.0);
                    let pulse = if hot { 1.11 + 0.03 * (age * 0.45).sin() } else { 1.0 };
                    gate.window.show(hot, (0.3 + 0.7 * entering) * pulse, (entering * 255.0) as u8);
                    gate.catch.as_mut().map_or(dragging, |catch| catch.step(dragging))
                }
                Phase::Swallowed => {
                    let part = age / f64::from(SWALLOW);
                    gate.window.show(true, 1.08 + 0.32 * part, ((1.0 - part).max(0.0) * 255.0) as u8);
                    let owed = gate.catch.as_mut().is_some_and(|catch| catch.step(false));
                    gate.age < SWALLOW || owed
                }
                Phase::Arriving => {
                    let left = ARRIVE.saturating_sub(gate.age);
                    let scale = 1.0 + if gate.window.returns() { -0.7 } else { 0.4 } * (1.0 - age / f64::from(ENTER)).max(0.0);
                    gate.window.show(false, scale, (left.min(8) * 255 / 8).min(gate.age * 255 / 4) as u8);
                    left > 0
                }
            }
        });
        if moving && inside {
            snap::off()
        } else {
            snap::restore()
        }
        !held && self.gates.is_empty()
    }

    /// O que ia na mão atravessou: a porta engole-o.
    pub fn swallow(&mut self) {
        FILE.store(false, Ordering::Relaxed);
        let (x, y) = cursor();
        let Some(screen) = screen_at((x, y)) else { return };
        for gate in &mut self.gates {
            if matches!(gate.phase, Phase::Open) && door::within(screen, gate.side, x, y) {
                (gate.phase, gate.age) = (Phase::Swallowed, 0);
                self.crossed = true;
            }
        }
    }

    /// Chegou uma coisa de outro computador: a outra metade, na borda mais perto do ponteiro.
    pub fn arrive(&mut self, doors: &[Door]) {
        let (x, y) = cursor();
        let Some(screen) = screen_at((x, y)) else { return };
        let away = |side: &Side| match side {
            Side::Left => x - screen.x,
            Side::Right => screen.x + screen.width - x,
            Side::Top => y - screen.y,
            Side::Bottom => screen.y + screen.height - y,
        };
        let here = doors.iter().filter(|door| door.on.is_none_or(|on| on == screen));
        let Some(nearest) = here.min_by(|a, b| away(&a.side).total_cmp(&away(&b.side))) else { return };
        let verb = if super::RETURNING.swap(false, Ordering::Relaxed) { "A voltar de" } else { "A chegar de" };
        self.gates.extend(open(std::slice::from_ref(nearest), || Phase::Arriving, verb));
        super::tick(true);
    }
}
