use std::sync::Mutex;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{desktop, edge};
use crate::appwindow::windows as appwindow;
use crate::input::edge::borders::Borders;
use crate::input::{Grab, Input};

pub(super) mod hand;
mod keyboard;
pub mod viewer_keys;

use keyboard::on_key;

/// O Windows chama os ganchos sem contexto: o estado tem de ser global.
static NOW: Mutex<Option<State>> = Mutex::new(None);

struct State {
    inputs: UnboundedSender<Input>,
    edges: Borders,
    suspended: bool,
    active: bool,
}

pub async fn capture(mut requests: UnboundedReceiver<Grab>, inputs: UnboundedSender<Input>) {
    let _ = inputs.send(Input::Screen(desktop()));
    tokio::spawn(super::elevated::watch(inputs.clone()));
    tokio::spawn(super::monitors::watch(inputs.clone()));
    *NOW.lock().unwrap() = Some(State { inputs, edges: Borders::default(), suspended: false, active: false });
    let mut hooked = false;
    while let Some(request) = requests.recv().await {
        // Só com bordas em uso é que os gestos passam por aqui.
        if !hooked && matches!(&request, Grab::Edges(edges) if !edges.is_empty()) {
            hooked = true;
            std::thread::spawn(hook);
        }
        let mut now = NOW.lock().unwrap();
        let Some(state) = now.as_mut() else { return };
        match request {
            Grab::Edges(edges) => {
                state.edges = edges;
                let _ = state.inputs.send(Input::Screen(desktop()));
            }
            Grab::Suspend(on) => state.suspended = on,
            Grab::Again => {}
            Grab::Release(at) => {
                state.active = false;
                // O gancho do rato volta a correr com esta chamada: primeiro larga-se a tranca.
                drop(now);
                if let Some((x, y)) = at {
                    unsafe { SetCursorPos(x as i32, y as i32) };
                }
            }
        }
    }
}

/// Os gestos deixaram de chegar aqui: o rato e o teclado voltam a ser só deste computador. Diz se
/// estavam noutro.
pub(super) fn lose() -> bool {
    NOW.lock().unwrap().as_mut().is_some_and(|state| std::mem::take(&mut state.active))
}

/// Os ganchos vivem no fio que os pôs, que tem de atender mensagens.
fn hook() {
    unsafe {
        let hooks =
            [SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), std::ptr::null_mut(), 0), SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), std::ptr::null_mut(), 0)];
        if hooks.iter().any(|hook| hook.is_null()) {
            if let Some(state) = NOW.lock().unwrap().as_ref() {
                let _ = state.inputs.send(Input::Problem("O Windows não deixou captar o rato e o teclado.".into()));
            }
            return;
        }
        if let Some(state) = NOW.lock().unwrap().as_ref() {
            hand::watching();
            edge::note(&state.inputs, "ganchos do rato e do teclado postos");
        }
        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
    }
}

const SWALLOW: LRESULT = 1;

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let event = unsafe { &*(data as *const MSLLHOOKSTRUCT) };
    // O que outro nó injeta aqui não volta a sair.
    if code >= 0 {
        if event.flags & LLMHF_INJECTED != 0 {
            appwindow::buttons::saw(message as u32, false);
            injected(message as u32, event);
        } else {
            hand::touched();
            let taken = mouse(message as u32, event);
            // Também os engolidos: o Windows não sabe deles.
            appwindow::buttons::saw(message as u32, taken);
            if taken {
                return SWALLOW;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}

/// Um rato movido por outro programa não passa a borda; diz-se, porque parece avaria.
fn injected(message: u32, event: &MSLLHOOKSTRUCT) {
    appwindow::portal::hook(message, event.pt);
    let now = NOW.lock().unwrap();
    let Some(state) = now.as_ref().filter(|state| !state.active && message == WM_MOUSEMOVE) else { return };
    if edge::pushed(&state.edges, event.pt).is_some() {
        edge::note(&state.inputs, "borda empurrada por um rato injetado (AnyDesk ou outro programa): não passa");
    }
}

fn mouse(message: u32, event: &MSLLHOOKSTRUCT) -> bool {
    let mut now = NOW.lock().unwrap();
    let Some(state) = now.as_mut() else { return false };
    let high = (event.mouseData >> 16) as i16;
    if !state.active {
        appwindow::pressed(message);
        appwindow::portal::hook(message, event.pt);
        crate::dropzone::hooked(message);
        if message != WM_MOUSEMOVE {
            return false;
        }
        // A arrastar uma janela para um nó que a mostra, a borda não leva o rato.
        let Some((side, x, y)) = edge::pushed(&state.edges, event.pt) else { return false };
        if state.suspended {
            edge::note(&state.inputs, "borda empurrada, mas suspensa: o outro está a mexer aqui ou deixou uma tecla premida");
            return false;
        }
        if appwindow::keeps(side, x, y) {
            edge::note(&state.inputs, appwindow::why_kept(side, x, y));
            return false;
        }
        if edge::carries_on(event.pt) {
            return false;
        }
        state.active = true;
        let _ = state.inputs.send(Input::Activated { side, x, y });
        return true;
    }
    let extra = if high == 1 { 275 } else { 276 };
    let input = match message {
        WM_MOUSEMOVE => {
            // O cursor não sai do sítio: a diferença é o movimento.
            let mut at = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut at) };
            Input::Motion((event.pt.x - at.x) as f32, (event.pt.y - at.y) as f32)
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP => Input::Button(272, message == WM_LBUTTONDOWN),
        WM_RBUTTONDOWN | WM_RBUTTONUP => Input::Button(273, message == WM_RBUTTONDOWN),
        WM_MBUTTONDOWN | WM_MBUTTONUP => Input::Button(274, message == WM_MBUTTONDOWN),
        WM_XBUTTONDOWN | WM_XBUTTONUP => Input::Button(extra, message == WM_XBUTTONDOWN),
        WM_MOUSEWHEEL => Input::Scroll(0, -i32::from(high)),
        WM_MOUSEHWHEEL => Input::Scroll(high.into(), 0),
        _ => return true,
    };
    let _ = state.inputs.send(input);
    true
}
