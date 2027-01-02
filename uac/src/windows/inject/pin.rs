//! Escrever o PIN: todo numa só chamada, para ninguém contar os algarismos pela hora da última tecla. Não passa pelo
//! caminho dos gestos, e o que se preparou apaga-se.
use std::ptr::write_volatile;
use std::sync::atomic::{Ordering, compiler_fence};

use bindnet_uac::lock::Pin;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT, SendInput, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};

use super::{local, scan};

const BACKSPACE: u16 = 0x0E;
const ENTER: u16 = 0x1C;

/// A fila de cima do teclado: as do lado dependem do Num Lock.
fn code(digit: u8) -> u16 {
    match digit {
        b'0' => 0x0B,
        _ => u16::from(digit - b'0') + 1,
    }
}

struct Typed(Vec<INPUT>);

impl Typed {
    fn of(pin: &Pin) -> Self {
        // Com o tamanho certo desde o início: crescer deixava uma cópia por apagar.
        let mut all = Vec::with_capacity(pin.digits().len() * 2);
        for digit in pin.digits() {
            all.extend([scan(code(*digit), false, true), scan(code(*digit), false, false)]);
        }
        Self(all)
    }

    fn wipe(&mut self) {
        for one in &mut self.0 {
            // SAFETY: é uma referência válida; volátil para o compilador não tirar a escrita.
            unsafe { write_volatile(one, std::mem::zeroed()) };
        }
        compiler_fence(Ordering::SeqCst);
    }
}

impl Drop for Typed {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// `false`: não entrou nenhuma tecla. A meio conta como escrito.
pub fn write(pin: &Pin) -> bool {
    let typed = Typed::of(pin);
    // SAFETY: o número e o tamanho declarados são os das estruturas.
    local::own(false, || unsafe { SendInput(typed.0.len() as u32, typed.0.as_ptr(), size_of::<INPUT>() as i32) }) > 0
}

/// Acorda o ecrã sem deixar nada no campo.
pub fn wake() -> bool {
    tap(BACKSPACE)
}

pub fn confirm() -> bool {
    tap(ENTER)
}

fn tap(code: u16) -> bool {
    super::send(&[scan(code, false, true), scan(code, false, false)])
}

/// Com uma destas premida, os algarismos eram outra coisa.
pub fn modified() -> bool {
    // SAFETY: só números.
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(|key| unsafe { GetAsyncKeyState(key.into()) } < 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sem injetar nada.
    #[test]
    fn each_digit_goes_down_and_up_on_the_top_row_and_is_wiped() {
        let mut typed = Typed::of(&Pin::typed(b"10952").unwrap());
        // SAFETY: são todas de teclado.
        let codes = |typed: &Typed| -> Vec<u16> { typed.0.iter().map(|one| unsafe { one.Anonymous.ki.wScan }).collect() };
        assert_eq!(codes(&typed), [2, 2, 11, 11, 10, 10, 6, 6, 3, 3]);
        assert_eq!(typed.0.len(), typed.0.capacity(), "não cresceu");
        typed.wipe();
        assert!(codes(&typed).iter().all(|code| *code == 0));
    }
}
