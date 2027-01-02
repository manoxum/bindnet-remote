//! `SendInput` na secretária onde o ajudante corre. Guarda o que ficou premido, para o repetir e largar.
pub mod local;
mod moves;
mod once;
pub mod pin;

use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use bindnet_uac::{Gesture, Held, Key};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS, OpenInputDesktop, SetThreadDesktop};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub use once::{click, press};

const TRAVEL: u32 = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;

/// O que está premido, e se já se fechou: depois disso nada mais entra.
static HELD: Mutex<(Option<Held>, bool)> = Mutex::new((None, false));

fn held() -> MutexGuard<'static, (Option<Held>, bool)> {
    HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn scan(code: u16, extended: bool, down: bool) -> INPUT {
    let flags = KEYEVENTF_SCANCODE | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if down { 0 } else { KEYEVENTF_KEYUP };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: code, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn button(button: u8, down: bool) -> INPUT {
    let flags = match (button, down) {
        (0, true) => MOUSEEVENTF_LEFTDOWN,
        (0, false) => MOUSEEVENTF_LEFTUP,
        (1, true) => MOUSEEVENTF_RIGHTDOWN,
        (1, false) => MOUSEEVENTF_RIGHTUP,
        (_, true) => MOUSEEVENTF_MIDDLEDOWN,
        (_, false) => MOUSEEVENTF_MIDDLEUP,
    };
    mouse(0, 0, 0, flags)
}

/// O deslocamento sem a aceleração do sistema, como o agente faz nas outras janelas. `None`: não se
/// sabe onde está o cursor, e a contar do zero saltava para o canto.
fn glide(x: i16, y: i16) -> Option<INPUT> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    let known = unsafe { GetCursorPos(&mut at) } != 0;
    known.then(|| aim(i64::from(at.x) + i64::from(x), i64::from(at.y) + i64::from(y)))
}

/// Ir a este ponto do ecrã.
fn aim(x: i64, y: i64) -> INPUT {
    // SAFETY: só devolve números.
    let [left, top, width, height] =
        unsafe { [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|what| i64::from(GetSystemMetrics(what))) };
    let scale = |at: i64, start: i64, size: i64| (((at - start).clamp(0, size.max(1) - 1) * 65536 + 32768) / size.max(1)) as i32;
    mouse(scale(x, left, width), scale(y, top, height), 0, TRAVEL)
}

/// Só leva o cursor, sem carregar em nada.
fn moving(inputs: &[INPUT]) -> bool {
    // SAFETY: lê-se como rato só o que o é.
    inputs.iter().all(|one| one.r#type == INPUT_MOUSE && unsafe { one.Anonymous.mi.dwFlags } == TRAVEL)
}

/// `false`: o Windows recusou, por exemplo com um UAC à frente.
fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: o número e o tamanho declarados são os das estruturas.
    local::own(moving(inputs), || unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) == inputs.len() as u32 })
}

fn perform(gesture: Gesture) -> bool {
    match gesture {
        Gesture::Move(x, y) => glide(x, y).is_some_and(|moved| send(&[moved])),
        Gesture::Button(which, down) => send(&[button(which, down)]),
        // Aqui a roda positiva sobe.
        Gesture::Wheel(x, y) => send(&[mouse(0, 0, -i32::from(y), MOUSEEVENTF_WHEEL), mouse(0, 0, x.into(), MOUSEEVENTF_HWHEEL)]),
        Gesture::Key(Key::Enter, down) => send(&[scan(0x1C, false, down)]),
        Gesture::Key(Key::Escape, down) => send(&[scan(0x01, false, down)]),
        Gesture::Key(Key::Tab, down) => send(&[scan(0x0F, false, down)]),
        Gesture::Scan(code, extended, down) => send(&[scan(code, extended, down)]),
        Gesture::Hold => true,
    }
}

/// `false`: já se fechou.
pub fn act(gesture: Gesture) -> bool {
    let mut state = held();
    if state.1 {
        return false;
    }
    state.0.get_or_insert_default().see(gesture, Instant::now());
    perform(gesture);
    true
}

pub fn holding() -> bool {
    held().0.as_ref().is_some_and(|held| !held.is_empty())
}

/// Passa esta linha para a secretária que agora recebe, para lá largar o que ficou premido quando o
/// ecrã bloqueado desapareceu. Só se injetam largadas depois disto.
pub fn follow_input() {
    // SAFETY: a secretária fica aberta até o processo sair; a linha não tem janelas nem ganchos.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS);
        if !desktop.is_null() && SetThreadDesktop(desktop) == 0 {
            CloseDesktop(desktop);
        }
    }
}

/// Repete a tecla premida e larga o que deixou de ser confirmado, ou tudo se já não for permitido
/// mexer. Nas janelas de administrador e no bloqueio.
pub fn keep(allowed: impl Fn() -> bool) {
    let (mut state, now) = (held(), Instant::now());
    let Some(held) = state.0.as_mut().filter(|held| !held.is_empty()) else { return };
    if held.lapsed(now) || !allowed() {
        let_go(held);
    } else if let Some(gesture) = held.due(now) {
        perform(gesture);
    }
}

fn let_go(held: &mut Held) {
    let failed = held.release().into_iter().filter(|gesture| !perform(*gesture)).collect();
    held.still(failed);
}

/// Larga tudo; `close`: e nada mais entra. `false`: o Windows ainda não deixou largar.
pub fn release(close: bool) -> bool {
    let mut state = held();
    state.1 |= close;
    state.0.as_mut().is_none_or(|held| {
        let_go(held);
        held.is_empty()
    })
}
