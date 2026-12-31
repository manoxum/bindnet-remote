//! Com o visor de uma projeção em primeiro plano, as teclas que o Windows faria suas vão para a
//! origem como se a janela as mandasse. O resto passa: é a página que o envia.
use std::collections::BTreeMap;
use std::sync::{Mutex, Once};

use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::appwindow::keys::system_takes;
use crate::input::keys;
use crate::screen::viewer::Event;
use crate::wire::frames::KEY;

#[derive(Default)]
struct Viewers {
    events: Option<UnboundedSender<Event>>,
    /// (título da janela, nó).
    open: Vec<(String, String)>,
    /// O que se apanhou ao premir: o largar segue para o mesmo nó, mude o foco ou não.
    held: BTreeMap<u16, String>,
}

static VIEWERS: Mutex<Viewers> = Mutex::new(Viewers { events: None, open: Vec::new(), held: BTreeMap::new() });
static HOOK: Once = Once::new();

/// Os visores de projeção que há agora; vazio, não se apanha nada. O gancho põe-se no primeiro.
pub fn show(events: UnboundedSender<Event>, open: Vec<(String, String)>) {
    let any = !open.is_empty();
    let mut now = VIEWERS.lock().unwrap();
    (now.events, now.open) = (Some(events), open);
    drop(now);
    if any {
        HOOK.call_once(|| drop(std::thread::spawn(hook)));
    }
}

/// O gancho vive neste fio, que tem de atender mensagens.
fn hook() {
    unsafe {
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), std::ptr::null_mut(), 0).is_null() {
            eprintln!("o Windows não deixou apanhar as teclas do sistema para a projeção");
            return;
        }
        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
    }
}

/// O rato e o teclado estão noutro nó: o gancho da captura trata das teclas.
fn away() -> bool {
    super::NOW.lock().unwrap().as_ref().is_some_and(|state| state.active)
}

fn held(key: i32) -> bool {
    (unsafe { GetAsyncKeyState(key) }) < 0
}

/// O nó cujo visor está em primeiro plano. O navegador pode juntar o seu nome ao título.
fn in_front(open: &[(String, String)]) -> Option<String> {
    let mut text = [0u16; 256];
    let length = unsafe { GetWindowTextW(GetForegroundWindow(), text.as_mut_ptr(), text.len() as i32) };
    let title = String::from_utf16_lossy(&text[..length.max(0) as usize]);
    let named = |name: &str| title.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(" - "));
    open.iter().find(|(name, _)| named(name)).map(|(_, node)| node.clone())
}

/// `true`: a tecla foi para a origem e o Windows daqui não a vê.
fn take(event: &KBDLLHOOKSTRUCT) -> bool {
    let Some(code) = keys::from_scan(event.scanCode as u16, event.flags & LLKHF_EXTENDED != 0) else { return false };
    let down = event.flags & LLKHF_UP == 0;
    let mut now = VIEWERS.lock().unwrap();
    let node = if !down {
        now.held.remove(&code)
    } else if now.held.contains_key(&code) {
        // Repetição do teclado: a origem já a tem premida.
        return true;
    } else if now.open.is_empty() || away() || !system_takes(code, held(VK_CONTROL.into()), held(VK_MENU.into())) {
        None
    } else {
        let node = in_front(&now.open);
        if let Some(node) = &node {
            now.held.insert(code, node.clone());
        }
        node
    };
    let (Some(node), Some(events)) = (node, &now.events) else { return false };
    let [high, low] = code.to_be_bytes();
    let _ = events.send(Event::Frame { node, kind: KEY, data: vec![high, low, down.into()] });
    true
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
    if code >= 0 && take(event) {
        if event.flags & LLKHF_INJECTED == 0 {
            super::hand::touched();
        }
        return super::SWALLOW;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}
