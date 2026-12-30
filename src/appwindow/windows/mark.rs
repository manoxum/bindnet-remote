//! O sinal visível na origem: um contorno vermelho à volta da janela solta, por onde os cliques
//! passam e que a captura da janela não apanha. O mesmo relógio vê se ela fechou ou mudou de tamanho.
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, RGN_DIFF, SetWindowRgn};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{Moved, side, watch, window};

const THICK: i32 = 4;

/// Enquanto existir, o contorno está à vista.
pub struct Mark(u32);

impl Mark {
    pub fn new(handle: isize) -> Mark {
        let (ready, thread) = std::sync::mpsc::channel();
        std::thread::spawn(move || draw(handle, &ready));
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

fn draw(handle: isize, ready: &std::sync::mpsc::Sender<u32>) {
    // SAFETY: a classe e a janela são deste fio, que atende as mensagens até WM_QUIT.
    unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.lpfnWndProc = Some(DefWindowProcW);
        class.lpszClassName = w!("BindnetWindowMark");
        class.hbrBackground = CreateSolidBrush(0x0000_00d0);
        RegisterClassW(&class);
        let style = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (none, data) = (std::ptr::null_mut(), std::ptr::null());
        let mark = CreateWindowExW(
            style,
            class.lpszClassName,
            w!("Bindnet: janela partilhada"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            none,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            data,
        );
        SetLayeredWindowAttributes(mark, 0, 255, LWA_ALPHA);
        let strip = side::Side::new(handle as HWND);
        let mut message: MSG = std::mem::zeroed();
        // A fila de mensagens existe antes de alguém poder pedir o fim.
        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        SetTimer(mark, 1, 100, None);
        let (mut place, mut size) = (None, None);
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_TIMER {
                let hwnd = handle as HWND;
                let Some(area) = window::bounds(hwnd).filter(|_| IsWindow(hwnd) != 0 && IsIconic(hwnd) == 0) else {
                    watch::tell(Moved::Lost(handle));
                    break;
                };
                if place != Some(area) {
                    place = Some(area);
                    let (x, y, width, height) = (area.x as i32 - THICK, area.y as i32 - THICK, area.width as i32 + 2 * THICK, area.height as i32 + 2 * THICK);
                    let ring = CreateRectRgn(0, 0, width, height);
                    let hole = CreateRectRgn(THICK, THICK, width - THICK, height - THICK);
                    CombineRgn(ring, ring, hole, RGN_DIFF);
                    DeleteObject(hole);
                    // O sistema fica dono do anel.
                    SetWindowRgn(mark, ring, 1);
                    SetWindowPos(mark, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    if size.replace((width, height)).is_some_and(|before| before != (width, height)) {
                        watch::tell(Moved::Resized(handle));
                    }
                }
            }
            DispatchMessageW(&message);
        }
        drop(strip);
        DestroyWindow(mark);
    }
}
