//! A janela elevada onde se escolhe o que se autoriza e se escreve o código. Programas sem direitos não lhe chegam: o Windows
//! não os deixa escrever nem carregar numa janela de administrador. Por isso é só aqui que se dá alguma coisa.
mod choice;
mod show;
mod teller;
mod template;

use std::cell::RefCell;
use std::sync::mpsc::Sender;

use bindnet_uac::Grant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::windows::Result;
use crate::windows::system::{failed, from_wide};
use show::show;
use teller::NEWS;
pub use teller::{News, Teller};
use template::{CODE, FAR, NEAR, UNLOCK, VIEW, template};

/// O código e o que estava marcado quando se carregou em «Autorizar».
pub type Typed = (String, Grant);

pub struct Window {
    teller: Teller,
    typed: Option<Sender<Typed>>,
}

// Uma janela por processo, no fio que a abriu.
thread_local! { static OPEN: RefCell<Option<Window>> = const { RefCell::new(None) }; }

impl Window {
    pub fn new(typed: Sender<Typed>) -> Self {
        Self { teller: Teller::default(), typed: Some(typed) }
    }

    pub fn teller(&self) -> Teller {
        self.teller.clone()
    }

    /// Até a pessoa a fechar.
    pub fn run(self) -> Result {
        OPEN.set(Some(self));
        let (template, none) = (template(), std::ptr::null_mut());
        // SAFETY: o modelo vive durante a chamada, alinhado a quatro bytes.
        let shown = unsafe { DialogBoxIndirectParamW(none, template.as_ptr().cast(), none, Some(proc), 0) };
        OPEN.set(None);
        if shown < 0 { Err(failed("abrir a janela do código")) } else { Ok(()) }
    }
}

fn allow(window: HWND, item: i32, on: bool) {
    // SAFETY: a janela é deste fio.
    unsafe { EnableWindow(GetDlgItem(window, item), on.into()) };
}

fn written(window: HWND) -> String {
    let mut text = [0u16; 16];
    // SAFETY: o tamanho declarado é o do tampão.
    unsafe { GetDlgItemTextW(window, CODE, text.as_mut_ptr(), text.len() as i32) };
    from_wide(&text)
}

/// Com o código inteiro, alguma coisa marcada, e só uma vez.
fn ready(window: HWND) -> bool {
    written(window).len() == 8 && choice::read(window).any() && OPEN.with_borrow(|open| open.as_ref().is_some_and(|open| open.typed.is_some()))
}

fn accept(window: HWND) {
    if !ready(window) {
        return;
    }
    let chosen = (written(window), choice::read(window));
    // Uma só tentativa por janela, e o que se grava é o que fica à vista.
    for item in [IDOK, CODE, VIEW, NEAR, FAR, UNLOCK] {
        allow(window, item, false);
    }
    if let Some(typed) = OPEN.with_borrow_mut(|open| open.as_mut().and_then(|open| open.typed.take())) {
        let _ = typed.send(chosen);
        // Largá-lo já dizia que a janela se fechou.
        std::mem::forget(typed);
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            allow(window, CODE, false);
            allow(window, IDOK, false);
            choice::start(window);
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
        WM_CTLCOLORSTATIC => choice::colour(first, second),
        WM_COMMAND => {
            match (first & 0xffff) as i32 {
                IDOK => accept(window),
                // SAFETY: a janela é deste fio.
                IDCANCEL => _ = unsafe { EndDialog(window, 0) },
                item @ (CODE | VIEW | NEAR | FAR | UNLOCK) => {
                    if item != CODE {
                        choice::follow(window);
                    }
                    allow(window, IDOK, ready(window));
                }
                _ => return 0,
            }
            1
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
