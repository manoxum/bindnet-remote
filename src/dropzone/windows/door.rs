//! A faixa por baixo da porta: enquanto o círculo «Enviar para» está à vista e o arrasto anda perto,
//! há lá um destino do tamanho dele. Largar em cima envia; só no último píxel é que o arrasto se
//! apanha para atravessar, e por isso um arrasto local que passe perto não fica preso.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};

use super::drop_target;
use super::held::{CARRYING, SHOWN};
use crate::appwindow::log::note_as;
use crate::appwindow::system::Moved;
use crate::appwindow::windows::buttons;
use crate::input::edge::{Area, door};
use crate::wire::frames::Side;

/// O lado cuja faixa se pediu pela porta (um bit), e o ecrã onde ela está.
static ASKED: AtomicU8 = AtomicU8::new(0);
static SCREEN: Mutex<(Option<Area>, Option<Instant>)> = Mutex::new((None, None));
/// O centro pode recusar a faixa: não se volta a pedir a cada passo da porta.
const AGAIN: Duration = Duration::from_millis(500);

fn cursor() -> (f64, f64) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    (at.x.into(), at.y.into())
}

/// Chamado pela porta a cada passo com um arrasto de ficheiros; sem faixa aberta, pede-a.
pub fn hover(side: Side, screen: Area, entering: bool) {
    let (x, y) = cursor();
    if entering {
        note_as("borda", &format!("ponteiro na porta {side:?}; por baixo está {}", buttons::describe((x as i32, y as i32))));
    }
    if CARRYING.load(Ordering::Relaxed) || SHOWN.load(Ordering::Relaxed) != 0 || !door::near(screen, side, x, y) {
        return;
    }
    let mut last = SCREEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if last.1.is_some_and(|at| at.elapsed() < AGAIN) {
        return;
    }
    *last = (Some(screen), Some(Instant::now()));
    ASKED.store(1 << side as u8, Ordering::Relaxed);
    SHOWN.store(1 << side as u8, Ordering::Relaxed);
    note_as("borda", &format!("porta à vista na borda {side:?} sem faixa por baixo: pede-se; {}", buttons::state()));
    crate::appwindow::windows::tell(Moved::Held(side));
}

/// Uma faixa aberta por empurrão não é a da porta.
pub fn forget() {
    ASKED.store(0, Ordering::Relaxed);
}

/// O ecrã, se a faixa que vai abrir é a da porta.
pub fn claim(side: Side) -> Option<Area> {
    (ASKED.swap(0, Ordering::Relaxed) == 1 << side as u8).then(|| SCREEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0).flatten()
}

pub fn area(screen: Area, side: Side) -> RECT {
    let [left, top, right, bottom] = door::rect(screen, side);
    RECT { left, top, right, bottom }
}

/// Um passo do relógio: longe da porta conta para fechar; e a paciência de uma faixa sem arrasto
/// só corre com o ponteiro no extremo, que é quando ela prende o rato.
pub fn step(screen: Area, side: Side, age: &mut u32, away: &mut u32) {
    let (x, y) = cursor();
    *away = if door::near(screen, side, x, y) { 0 } else { *away + 1 };
    if !door::at_edge(screen, side, x, y) {
        *age = (*age).min(1);
    }
}

/// Pode cancelar-se o arrasto e levá-lo? Na faixa da porta, só no extremo.
pub fn takes(screen: Option<Area>, side: Side, target: &drop_target::Registered) -> bool {
    let Some(screen) = screen else { return true };
    let (x, y) = cursor();
    let there = door::at_edge(screen, side, x, y);
    if there {
        target.begin_take();
    }
    there
}

/// Há um arrasto de ficheiros à vista e nada entrou: esconde-se e mostra-se, para o programa que
/// arrasta voltar a perguntar quem está debaixo do ponteiro.
pub fn insist(strip: HWND, entered: bool, age: u32) {
    if entered || !(age + 1).is_multiple_of(20) || !crate::appwindow::windows::portal::files() {
        return;
    }
    note_as("borda", &format!("nada entrou ainda na faixa: mostra-se outra vez; {}", buttons::state()));
    // SAFETY: a janela é deste fio.
    unsafe {
        ShowWindow(strip, SW_HIDE);
        ShowWindow(strip, SW_SHOWNOACTIVATE);
    }
}

pub fn closed(entered: bool) {
    note_as("borda", &format!("faixa da porta fechada; o arrasto {}; {}", if entered { "entrou nela" } else { "nunca entrou" }, buttons::state()));
}
