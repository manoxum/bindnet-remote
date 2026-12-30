//! A referência no Windows: um rótulo que segue o ponteiro e que o rato atravessa. Não há arrasto
//! do sistema; ao largar vê-se que pasta está por baixo.
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::Spot;
use crate::preview::Preview;

pub mod card;
mod folder;
mod icon;
pub mod paint;
pub mod skeleton;
mod under;

/// A referência viva e a que se mandou largar; um número novo acaba com a anterior.
static NOW: AtomicU32 = AtomicU32::new(0);
/// A miniatura à espera de ser posta, com o número da referência a que pertence.
static PICTURE: Mutex<Option<(u32, Preview)>> = Mutex::new(None);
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
/// `size`: o esqueleto de uma janela, em milésimos do ecrã.
pub fn ghost(label: String, local: bool, size: Option<(u16, u16)>) -> impl Future<Output = Option<Spot>> + Send + 'static {
    let mine = NOW.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let (done, spot) = oneshot::channel();
    crate::appwindow::windows::portal::arrive();
    std::thread::spawn(move || {
        let _ = done.send(run(&label, local, size, mine));
    });
    async move { spot.await.ok().flatten() }
}

pub fn preview(picture: Preview) {
    *PICTURE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((NOW.load(Ordering::Relaxed), picture));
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

fn run(label: &str, local: bool, size: Option<(u16, u16)>, mine: u32) -> Option<Spot> {
    let text: Vec<u16> = OsString::from(label).encode_wide().chain(Some(0)).collect();
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    // SAFETY: a janela é deste fio, que atende as mensagens até a fechar; o texto acaba em zero.
    unsafe {
        let (none, menu, shape) = (std::ptr::null_mut(), std::ptr::null_mut(), WS_POPUP | WS_VISIBLE | WS_BORDER | CENTRED);
        let (wide, high) = size.map_or((340, 92), skeleton::extent);
        // O cartão vai ao lado do ponteiro; o esqueleto fica agarrado pela barra de título.
        let (dx, dy) = size.map_or((16, 16), |_| (-wide / 2, -16));
        let window = CreateWindowExW(style, w!("STATIC"), text.as_ptr(), shape, -9000, -9000, wide, high, none, menu, none, std::ptr::null());
        if window.is_null() {
            return None;
        }
        let icon = size.is_none().then(|| icon::of(label)).flatten();
        if let Some(icon) = icon {
            SetPropW(window, card::ICON, icon);
        }
        paint::keep(window, None);
        if size.is_some() {
            SetPropW(window, card::SKELETON, std::ptr::without_provenance_mut(1));
        }
        card::dress(window);
        SetLayeredWindowAttributes(window, 0, if size.is_some() { 238 } else { 248 }, LWA_ALPHA);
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
            SetWindowPos(window, HWND_TOPMOST, at.x + dx, at.y + dy, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            let ready = PICTURE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take_if(|(of, _)| *of == mine);
            if let Some((_, picture)) = ready {
                paint::keep(window, Some(picture));
                InvalidateRect(window, std::ptr::null(), 1);
            }
            if size.is_none() {
                below.look(window, label, at);
            }
            std::thread::sleep(STEP);
        };
        RemovePropW(window, card::ICON);
        RemovePropW(window, card::SKELETON);
        paint::keep(window, None);
        DestroyWindow(window);
        if let Some(icon) = icon {
            DestroyIcon(icon);
        }
        if dropped && size.is_some() {
            skeleton::dropped(dx, dy);
        }
        dropped.then(under::spot)
    }
}
