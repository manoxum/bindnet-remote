//! A janela elevada onde se escreve o código. Programas sem direitos não lhe chegam: o Windows não os deixa escrever nem
//! carregar numa janela de administrador.
mod teller;
mod template;

use std::cell::RefCell;
use std::sync::mpsc::Sender;

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::windows::Result;
use crate::windows::system::{failed, from_wide, wide};
use teller::NEWS;
pub use teller::{News, Teller};
use template::{CODE, TEXT, template};

const OK: usize = IDOK as usize;
const CANCEL: usize = IDCANCEL as usize;

const WAITING: &str = "Vai deixar OUTRO computador ver e responder aos pedidos de administrador DESTE, dentro da projeção.\n\n\
    Quem controlar esse computador pode tornar-se administrador deste, mesmo de longe.\n\n\
    À espera do outro computador…";
const WRITE: &str = "Vai deixar OUTRO computador ver e responder aos pedidos de administrador DESTE, dentro da projeção.\n\n\
    Quem controlar esse computador pode tornar-se administrador deste, mesmo de longe.\n\n\
    Para o permitir, escreva o código de 8 algarismos que está agora no ecrã do outro computador:";
const DONE: &str = "Ligado.\n\nFalta carregar em «Ficou ligado» no outro computador.\n\n\
    Para retirar: «Retirar o acesso», no Bindnet deste computador.";

pub struct Window {
    teller: Teller,
    typed: Option<Sender<String>>,
}

// Uma janela por processo, no fio que a abriu.
thread_local! { static OPEN: RefCell<Option<Window>> = const { RefCell::new(None) }; }

impl Window {
    pub fn new(typed: Sender<String>) -> Self {
        Self { teller: Teller::default(), typed: Some(typed) }
    }

    pub fn teller(&self) -> Teller {
        self.teller.clone()
    }

    /// Até a pessoa a fechar.
    pub fn run(self) -> Result {
        OPEN.set(Some(self));
        let (template, none) = (template(WAITING), std::ptr::null_mut());
        // SAFETY: o modelo vive durante a chamada, alinhado a quatro bytes.
        let shown = unsafe { DialogBoxIndirectParamW(none, template.as_ptr().cast(), none, Some(proc), 0) };
        OPEN.set(None);
        if shown < 0 { Err(failed("abrir a janela do código")) } else { Ok(()) }
    }
}

fn say(window: HWND, text: &str) {
    // SAFETY: texto terminado em zero.
    unsafe { SetDlgItemTextW(window, TEXT, wide(text).as_ptr()) };
}

fn allow(window: HWND, item: i32, on: bool) {
    // SAFETY: a janela é deste fio.
    unsafe { EnableWindow(GetDlgItem(window, item), on.into()) };
}

fn show(window: HWND, news: News) {
    let code = matches!(news, News::Code);
    match &news {
        News::Code => say(window, WRITE),
        News::Done => say(window, DONE),
        News::Failed(why) => say(window, why),
    }
    allow(window, CODE, code);
    allow(window, IDOK, false);
    // SAFETY: a janela é deste fio.
    unsafe {
        if code {
            SetFocus(GetDlgItem(window, CODE));
        } else {
            ShowWindow(GetDlgItem(window, CODE), SW_HIDE);
            ShowWindow(GetDlgItem(window, IDOK), SW_HIDE);
            SetDlgItemTextW(window, IDCANCEL, wide("Fechar").as_ptr());
            SetFocus(GetDlgItem(window, IDCANCEL));
        }
    }
}

fn written(window: HWND) -> String {
    let mut text = [0u16; 16];
    // SAFETY: o tamanho declarado é o do tampão.
    unsafe { GetDlgItemTextW(window, CODE, text.as_mut_ptr(), text.len() as i32) };
    from_wide(&text)
}

unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            allow(window, CODE, false);
            allow(window, IDOK, false);
            OPEN.with_borrow(|open| open.as_ref().map(|open| open.teller.clone())).unwrap_or_default().open(window);
            // O que se disse antes de haver janela.
            // SAFETY: só põe uma mensagem na fila.
            unsafe { PostMessageW(window, NEWS, 0, 0) };
            1
        }
        NEWS => {
            let news = OPEN.with_borrow(|open| open.as_ref().map(|open| open.teller.take())).unwrap_or_default();
            news.into_iter().for_each(|news| show(window, news));
            1
        }
        WM_COMMAND => {
            match first & 0xffff {
                OK if written(window).len() == 8 => {
                    // Uma só tentativa por janela.
                    allow(window, IDOK, false);
                    allow(window, CODE, false);
                    if let Some(typed) = OPEN.with_borrow_mut(|open| open.as_mut().and_then(|open| open.typed.take())) {
                        let _ = typed.send(written(window));
                        // Largá-lo já dizia que a janela se fechou.
                        std::mem::forget(typed);
                    }
                }
                CANCEL => _ = unsafe { EndDialog(window, 0) },
                item if item == CODE as usize => allow(window, IDOK, written(window).len() == 8),
                _ => return 0,
            }
            1
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
