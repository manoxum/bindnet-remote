//! Os relógios dos avisos, e quanto dura cada um.
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::Notes;

pub const LATE_TIMER: usize = 10;
pub const TEXT_TIMER: usize = 11;
pub const HINT_TIMER: usize = 12;
pub const WALL_TIMER: usize = 13;
pub const WALL_READY_TIMER: usize = 14;
pub const BACK_TIMER: usize = 15;
pub const BASE_TIMER: usize = 16;
pub const BUSY_TIMER: usize = 17;
/// O anel de um pedido de UAC, e a espera depois de «Responder».
pub const ASK_TIMER: usize = 18;
pub const ARM_TIMER: usize = 19;
/// Sem imagem durante isto, diz-se; e quanto dura a explicação de como sair.
pub const LATE_AFTER: u32 = 5000;
pub const HINT: u32 = 10_000;
pub const BACK: u32 = 2600;
pub const BUSY: u32 = 4000;

impl Notes {
    pub(super) fn start(&self, timer: usize, millis: u32) {
        // SAFETY: a janela é deste fio; o mesmo número recomeça a espera.
        unsafe { SetTimer(self.window, timer, millis, None) };
    }

    pub(super) fn stop(&self, timer: usize) {
        // SAFETY: a janela é deste fio; parar um relógio que não existe não faz nada.
        unsafe { KillTimer(self.window, timer) };
    }
}
