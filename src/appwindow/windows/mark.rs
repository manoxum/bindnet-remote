//! A cortina na origem: uma tampa opaca sobre a janela solta, a dizer para onde foi. Os cliques
//! passam por ela e a captura da janela não a apanha. Vive num fio próprio, que também vê se a janela
//! fechou ou mudou de tamanho; se o agente morrer, o sistema leva-a com ele.
use std::cell::Cell;

use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::curtain::{self, BORDER};
use super::{Moved, side, watch, window};
use crate::appwindow::log::note;
use crate::screen::win::veil;

thread_local! {
    /// A janela tapada por este fio.
    static COVERED: Cell<isize> = const { Cell::new(0) };
}

/// Enquanto existir, a cortina está posta.
pub struct Mark(u32);

impl Mark {
    /// `name`: o nó para onde está espelhada.
    pub fn new(handle: isize, name: &str) -> Mark {
        let name = if name.is_empty() { "outro computador" } else { name };
        let title: Vec<u16> = format!("Espelhada em {name}").encode_utf16().chain([0]).collect();
        let (ready, thread) = std::sync::mpsc::channel();
        std::thread::spawn(move || draw(handle, &title, &ready));
        Mark(thread.recv().unwrap_or(0))
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        // SAFETY: o fim do fio leva a janela consigo.
        if self.0 != 0 {
            unsafe { PostThreadMessageW(self.0, WM_QUIT, 0, 0) };
        }
    }
}

/// A janela mexeu-se ou outra veio à frente: acerta-se já, sem esperar pelo relógio.
unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND || object == OBJID_WINDOW && hwnd as isize == COVERED.get() {
        // SAFETY: mensagem para este mesmo fio.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_TIMER, 0, 0) };
    }
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: o que se escreve é nosso e do tamanho dito.
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut value).cast(), size_of::<u32>() as u32) };
    value != 0
}

/// Põe a cortina logo por cima de `hwnd`: o que estiver à frente dela continua à frente.
unsafe fn cover(mark: HWND, hwnd: HWND) {
    // SAFETY: só muda a ordem das janelas.
    unsafe {
        let above = GetWindow(hwnd, GW_HWNDPREV);
        if above != mark {
            let after = if above.is_null() { HWND_TOPMOST } else { above };
            SetWindowPos(mark, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

fn draw(handle: isize, title: &[u16], ready: &std::sync::mpsc::Sender<u32>) {
    COVERED.set(handle);
    // SAFETY: a classe, a janela e os ganchos são deste fio, que atende as mensagens até WM_QUIT.
    unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = CS_HREDRAW | CS_VREDRAW;
        class.lpfnWndProc = Some(curtain::proc);
        class.lpszClassName = w!("BindnetWindowMark");
        RegisterClassW(&class);
        let style = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (none, menu, data) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        let mark = CreateWindowExW(style, class.lpszClassName, title.as_ptr(), WS_POPUP, 0, 0, 0, 0, none, menu, none.cast(), data);
        SetLayeredWindowAttributes(mark, 0, 255, LWA_ALPHA);
        if mark.is_null() {
            note(&format!("o Windows não criou a cortina (erro {})", GetLastError()));
        }
        let strip = side::Side::new(handle as HWND);
        let mut message: MSG = std::mem::zeroed();
        // A fila de mensagens existe antes de alguém poder pedir o fim.
        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        SetTimer(mark, 1, 100, None);
        let (mut process, hwnd) = (0, handle as HWND);
        let thread = GetWindowThreadProcessId(hwnd, &mut process);
        let flags = WINEVENT_OUTOFCONTEXT;
        let moves = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, none.cast(), Some(changed), process, thread, flags);
        let fronts = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, none.cast(), Some(changed), 0, 0, flags);
        let (mut place, mut size, mut said) = (None, None, None);
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_TIMER {
                let Some(area) = window::bounds(hwnd).filter(|_| IsWindow(hwnd) != 0 && IsIconic(hwnd) == 0) else {
                    watch::tell(Moved::Lost(handle));
                    break;
                };
                // Noutra área de trabalho virtual a cortina não fica a pairar.
                if cloaked(hwnd) {
                    ShowWindow(mark, SW_HIDE);
                    if said.replace((true, false)) != Some((true, false)) {
                        note(&curtain::state(mark, hwnd, true, veil::hides(hwnd)));
                    }
                    place = None;
                    continue;
                }
                if place != Some(area) {
                    place = Some(area);
                    let (x, y, width, height) =
                        (area.x as i32 - BORDER, area.y as i32 - BORDER, area.width as i32 + 2 * BORDER, area.height as i32 + 2 * BORDER);
                    SetWindowPos(mark, std::ptr::null_mut(), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOZORDER);
                    if size.replace((width, height)).is_some_and(|before| before != (width, height)) {
                        watch::tell(Moved::Resized(handle));
                    }
                }
                cover(mark, hwnd);
                // Escondida de verdade, não há nada a tapar.
                let veiled = veil::hides(hwnd);
                ShowWindow(mark, if veiled { SW_HIDE } else { SW_SHOWNA });
                // Só quando muda: o relógio bate dez vezes por segundo.
                if said.replace((false, veiled)) != Some((false, veiled)) {
                    note(&curtain::state(mark, hwnd, false, veiled));
                }
            }
            DispatchMessageW(&message);
        }
        for hook in [moves, fronts] {
            UnhookWinEvent(hook);
        }
        drop(strip);
        DestroyWindow(mark);
    }
}
