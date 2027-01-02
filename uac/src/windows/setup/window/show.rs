//! O que a janela diz a cada passo: à espera, a pedir o código, e no fim só como correu.
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::allow;
use super::teller::News;
use super::template::{ASK, CHOICES, CODE, TEXT};
use crate::windows::system::wide;

const WRITE: &str = "Código que está no outro computador:";
const DONE: &str = "Ligado.\n\nFalta confirmar no outro computador e escolher lá a palavra dos pedidos verdadeiros.\n\n\
    Para retirar: «Retirar», no acordo com ele, no Bindnet deste computador.";

fn say(window: HWND, item: i32, text: &str) {
    // SAFETY: texto terminado em zero.
    unsafe { SetDlgItemTextW(window, item, wide(text).as_ptr()) };
}

pub fn show(window: HWND, news: News) {
    let end = match news {
        News::Code => {
            say(window, ASK, WRITE);
            allow(window, CODE, true);
            // SAFETY: a janela é deste fio.
            return unsafe { _ = SetFocus(GetDlgItem(window, CODE)) };
        }
        News::Done => DONE.to_string(),
        News::Failed(why) => why,
    };
    // SAFETY: a janela e o que tem são deste fio; o texto passa a ter a altura do que saiu.
    unsafe {
        for item in CHOICES.into_iter().chain([IDOK]) {
            allow(window, item, false);
            ShowWindow(GetDlgItem(window, item), SW_HIDE);
        }
        let mut area = RECT { left: 0, top: 0, right: 266, bottom: 120 };
        MapDialogRect(window, &mut area);
        SetWindowPos(GetDlgItem(window, TEXT), std::ptr::null_mut(), 0, 0, area.right, area.bottom, SWP_NOMOVE | SWP_NOZORDER);
        say(window, TEXT, &end);
        say(window, IDCANCEL, "Fechar");
        SetFocus(GetDlgItem(window, IDCANCEL));
    }
}
