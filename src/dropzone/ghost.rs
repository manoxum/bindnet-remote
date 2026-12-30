//! A referência no Windows: um rótulo que segue o ponteiro e que o rato atravessa. Não há arrasto
//! do sistema; ao largar vê-se que pasta está por baixo.
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::Spot;

pub mod card;
mod folder;
mod icon;
mod under;

/// A referência viva e a que se mandou largar; um número novo acaba com a anterior.
static NOW: AtomicU32 = AtomicU32::new(0);
static LAND: AtomicU32 = AtomicU32::new(0);
/// O largar físico daqui, visto pelo gancho: só conta para a referência que o rato daqui leva.
static UP: AtomicU32 = AtomicU32::new(0);
const CENTRED: u32 = 0x1;
const STEP: Duration = Duration::from_millis(15);
const LONGEST: Duration = Duration::from_secs(60);

pub fn can_take() -> bool {
    true
}

/// `local`: o botão é o deste computador. `None`: desistiu-se.
pub fn ghost(label: String, local: bool) -> impl Future<Output = Option<Spot>> + Send + 'static {
    let mine = NOW.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let (done, spot) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(run(&label, local, mine));
    });
    async move { spot.await.ok().flatten() }
}

pub fn land() {
    LAND.store(NOW.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Chamado pelo gancho do rato, só fora de outro nó.
pub fn hooked(message: u32) {
    if super::screen::primary_up(message) {
        released_here();
    }
}

fn released_here() {
    UP.store(NOW.load(Ordering::Relaxed), Ordering::Relaxed);
}

pub fn unghost() {
    NOW.fetch_add(1, Ordering::Relaxed);
}

fn run(label: &str, local: bool, mine: u32) -> Option<Spot> {
    let text: Vec<u16> = OsString::from(label).encode_wide().chain(Some(0)).collect();
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    // SAFETY: a janela é deste fio, que atende as mensagens até a fechar; o texto acaba em zero.
    unsafe {
        let (none, menu, shape) = (std::ptr::null_mut(), std::ptr::null_mut(), WS_POPUP | WS_VISIBLE | WS_BORDER | CENTRED);
        let window = CreateWindowExW(style, w!("STATIC"), text.as_ptr(), shape, -500, -500, 300, 76, none, menu, none, std::ptr::null());
        if window.is_null() {
            return None;
        }
        let icon = icon::of(label);
        if let Some(icon) = icon {
            SetPropW(window, card::ICON, icon);
        }
        card::dress(window);
        SetLayeredWindowAttributes(window, 0, 235, LWA_ALPHA);
        let started = Instant::now();
        let mut message: MSG = std::mem::zeroed();
        let mut below = under::Under::new();
        let dropped = loop {
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
            let escaped = local && GetAsyncKeyState(VK_ESCAPE.into()) < 0;
            if escaped || NOW.load(Ordering::Relaxed) != mine || started.elapsed() > LONGEST {
                break false;
            }
            // O Windows não sabe de um botão premido que o gancho engoliu: conta o largar que ele vir.
            if LAND.load(Ordering::Relaxed) == mine || local && UP.load(Ordering::Relaxed) == mine {
                break true;
            }
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            SetWindowPos(window, HWND_TOPMOST, at.x + 16, at.y + 16, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            below.look(window, label, at);
            std::thread::sleep(STEP);
        };
        RemovePropW(window, card::ICON);
        DestroyWindow(window);
        if let Some(icon) = icon {
            DestroyIcon(icon);
        }
        dropped.then(folder::under_cursor)
    }
}
