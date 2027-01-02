//! A janela da doca, encostada à base do monitor: sobe, desce, e diz em que botão se carregou. Sem nada a
//! dizer não existe no ecrã, e a imagem vai direta ao monitor.
use std::cell::RefCell;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::draw::measure;
use super::layout::{Plan, plan};
use super::scene::{Scene, Size};
pub use motion::Area;
use motion::{Shown, Step};

pub mod hand;
pub mod motion;
mod press;
mod proc;

pub use press::Press;

/// Ditos à janela da projeção: carregou-se num botão, e o rato saiu dos comandos.
pub const PRESSED: u32 = WM_APP + 4;
pub const LEFT: u32 = WM_APP + 5;
/// Um pedido de UAC está à vista, inteiro; carregou-se e largou-se nele, neste ponto; e só se carregou.
pub const PAINTED: u32 = WM_APP + 6;
pub const CLICKED: u32 = WM_APP + 7;
pub const TOUCHED: u32 = WM_APP + 8;
/// De quanto em quanto se anima.
const BEAT: u32 = 33;

// Há uma doca por processo.
thread_local! { static SHOWN: RefCell<Option<(Area, Shown)>> = const { RefCell::new(None) }; }

pub struct Dock {
    pub window: HWND,
}

impl Dock {
    pub fn new(owner: HWND) -> Dock {
        // SAFETY: a classe e a janela são deste fio, e a dona leva-a consigo ao fechar.
        unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(proc::proc);
            class.lpszClassName = w!("BindnetProjectionNote");
            class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            RegisterClassW(&class);
            let (style, none) = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, std::ptr::null_mut());
            Dock { window: CreateWindowExW(style, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, owner, none, none, std::ptr::null()) }
        }
    }

    /// Devolve a altura que a imagem tem de ceder: nenhuma aos comandos, que só lá estão com o rato.
    pub fn show(&self, scene: Option<Scene>, area: Area) -> u32 {
        let dots = self.dots();
        let Some(scene) = scene else {
            SHOWN.with_borrow_mut(|shown| shown.as_mut().map(|(_, shown)| shown.wanted = 0));
            return 0;
        };
        let before = SHOWN.take().map(|(_, shown)| shown);
        let (tall, since, told) = before.as_ref().map_or((0, Instant::now(), 0), |shown| (shown.tall, shown.since, shown.told));
        // Saiu da vista: se voltar, volta-se a dizer.
        let told = if scene.ask.is_some() { told } else { 0 };
        let plan = self.plan(&scene, (area.2, area.3), dots);
        let kept = if scene.size == Size::Deck { 0 } else { plan.height as u32 };
        let calm = calm();
        let shown = Shown { wanted: plan.height, scene, plan, dots, hover: None, tall: if calm { 0 } else { tall }, away: 0, since, calm, told };
        SHOWN.set(Some((area, shown)));
        // SAFETY: a janela e o relógio são deste fio.
        unsafe {
            SetTimer(self.window, 1, BEAT, None);
            InvalidateRect(self.window, std::ptr::null(), 0);
        }
        beat(self.window);
        kept
    }

    pub fn dots(&self) -> i32 {
        // SAFETY: só lê, do monitor da dona.
        unsafe { GetDpiForWindow(GetWindow(self.window, GW_OWNER)) }.max(96) as i32
    }

    fn plan(&self, scene: &Scene, size: (i32, i32), dots: i32) -> Plan {
        // SAFETY: o contexto devolve-se a seguir.
        unsafe {
            let dc = GetDC(self.window);
            let plan = plan(scene, size, dots, |text, letter| measure(dc, dots, text, letter));
            ReleaseDC(self.window, dc);
            plan
        }
    }
}

fn calm() -> bool {
    let mut moves = 1i32;
    // SAFETY: saída local do tamanho pedido.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut moves).cast(), 0) != 0 && moves == 0 }
}

/// Um passo: a altura, o botão debaixo do rato, e as ondas.
fn beat(window: HWND) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: saída local.
    unsafe { GetCursorPos(&mut at) };
    let moved = SHOWN.with_borrow_mut(|shown| {
        let (area, shown) = shown.as_mut()?;
        let step = shown.step(*area, (at.x, at.y));
        let fresh = shown.untold().is_some();
        Some((step, fresh, shown.moves().then_some(shown.plan.orb)))
    });
    let Some((Step { place: [x, y, width, tall], grew, changed, leaves }, fresh, orb)) = moved else { return };
    // SAFETY: a janela é deste fio; à dona só se põe uma mensagem na fila.
    unsafe {
        if tall == 0 {
            KillTimer(window, 1);
            ShowWindow(window, SW_HIDE);
            return SHOWN.set(None);
        }
        if grew {
            SetWindowPos(window, HWND_TOP, x, y, width, tall, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        if changed || fresh {
            InvalidateRect(window, std::ptr::null(), 0);
        } else if let Some([left, top, side]) = orb {
            InvalidateRect(window, &RECT { left, top, right: left + side, bottom: top + side }, 0);
        }
        if leaves {
            PostMessageW(GetWindow(window, GW_OWNER), LEFT, 0, 0);
        }
    }
}
