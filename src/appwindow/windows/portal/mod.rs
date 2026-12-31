//! A porta de transferência no Windows, num fio próprio: o gancho do rato só lê átomos e avisa o
//! princípio e o fim de um arrasto. Em repouso não há janelas nem relógio.
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::watch::MOVING;
use crate::input::edge::door;
use crate::wire::frames::Side;

mod detect;
mod gate;
mod paint;
mod snap;

/// Píxeis com o botão premido a partir dos quais se vai ver se é um arrasto.
const DRAGGED: i32 = 24;
const BEGIN: u32 = WM_APP + 1;
const SWALLOW: u32 = WM_APP + 2;
const ARRIVE: u32 = WM_APP + 3;

static DOORS: Mutex<Vec<(Side, String)>> = Mutex::new(vec![]);
static ANY: AtomicBool = AtomicBool::new(false);
/// Há um arrasto de ficheiros, visto pelo fio da porta.
pub(super) static FILE: AtomicBool = AtomicBool::new(false);
static ARMED: AtomicBool = AtomicBool::new(false);
static DOWN_X: AtomicI32 = AtomicI32::new(0);
static DOWN_Y: AtomicI32 = AtomicI32::new(0);
static THREAD: OnceLock<u32> = OnceLock::new();
static RUNNING: AtomicU32 = AtomicU32::new(0);

fn doors() -> MutexGuard<'static, Vec<(Side, String)>> {
    DOORS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn set(list: Vec<(Side, String)>) {
    ANY.store(!list.is_empty(), Ordering::Relaxed);
    *doors() = list;
    THREAD.get_or_init(start);
}

fn start() -> u32 {
    let (ready, id) = std::sync::mpsc::channel();
    std::thread::spawn(move || run(ready));
    id.recv().unwrap_or(0)
}

fn post(message: u32) {
    if let Some(thread) = THREAD.get() {
        // SAFETY: só se entrega uma mensagem, sem esperar.
        unsafe { PostThreadMessageW(*thread, message, 0, 0) };
    }
}

/// Chamado pelo gancho do rato (o daqui e o injetado): sem espera nenhuma.
pub fn hook(message: u32, at: POINT) {
    match message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            DOWN_X.store(at.x, Ordering::Relaxed);
            DOWN_Y.store(at.y, Ordering::Relaxed);
            ARMED.store(ANY.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => ARMED.store(false, Ordering::Relaxed),
        WM_MOUSEMOVE if ARMED.load(Ordering::Relaxed) => {
            let far = (at.x - DOWN_X.load(Ordering::Relaxed)).abs().max((at.y - DOWN_Y.load(Ordering::Relaxed)).abs());
            if far > DRAGGED && ARMED.swap(false, Ordering::Relaxed) {
                post(BEGIN);
            }
        }
        _ => {}
    }
}

/// O ícone do sistema diz que há um arrasto de ficheiros em curso.
pub fn files() -> bool {
    FILE.load(Ordering::Relaxed)
}

/// Começou um arrasto de janela.
pub fn window() {
    if ANY.load(Ordering::Relaxed) {
        post(BEGIN);
    }
}

pub fn swallow() {
    post(SWALLOW);
}

/// A próxima chegada é um regresso do que se levava: a porta diz isso.
pub(super) static RETURNING: AtomicBool = AtomicBool::new(false);

pub fn returning() {
    RETURNING.store(true, Ordering::Relaxed);
}

pub fn arrive() {
    post(ARRIVE);
}

/// Com um arrasto (janela ou ficheiro), só a porta deixa passar; sem ele, a borda toda, como sempre.
pub fn lets(side: Side, x: f64, y: f64) -> bool {
    let inside = super::window::screen_at((x, y)).is_none_or(|screen| door::within(screen, side, x, y));
    let (window, files) = (MOVING.load(Ordering::Relaxed) != 0, FILE.load(Ordering::Relaxed));
    !door::holds_back(super::watch::button_down(), window, files, inside)
}

fn run(ready: std::sync::mpsc::Sender<u32>) {
    // SAFETY: fio nosso, com as suas janelas e o seu relógio.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        // Cria a fila de mensagens antes de se dizer quem se é.
        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let mut show = gate::Show::default();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            match message.message {
                BEGIN => tick(true),
                SWALLOW => show.swallow(),
                ARRIVE => show.arrive(&doors()),
                WM_TIMER => {
                    if show.step(&doors()) {
                        tick(false);
                        snap::restore();
                    }
                }
                _ => {
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

/// O relógio de 30 ms só existe enquanto há um arrasto ou uma animação.
fn tick(on: bool) {
    // SAFETY: relógio deste fio.
    unsafe {
        let running = RUNNING.load(Ordering::Relaxed) as usize;
        if on && running == 0 {
            RUNNING.store(SetTimer(std::ptr::null_mut(), 0, 30, None) as u32, Ordering::Relaxed);
        } else if !on && running != 0 {
            KillTimer(std::ptr::null_mut(), running);
            RUNNING.store(0, Ordering::Relaxed);
        }
    }
}
