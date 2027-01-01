//! Uma leitura ou escrita que decorre enquanto se faz outra coisa.
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};

use crate::windows::Result;
use crate::windows::system::{Handle, event, failed};

/// Uma operação a decorrer. O Windows escreve aqui enquanto ela dura: só se larga depois de acabada ou anulada.
pub struct Turn {
    pub about: Box<OVERLAPPED>,
    pub done: Handle,
    pub pending: bool,
}

impl Turn {
    pub fn new() -> Result<Self> {
        let done = event().ok_or_else(|| failed("preparar o canal"))?;
        Ok(Self { about: Box::default(), done, pending: false })
    }

    /// Uma estrutura limpa para a operação seguinte; nunca com outra a decorrer.
    pub fn fresh(&mut self) -> *mut OVERLAPPED {
        debug_assert!(!self.pending);
        *self.about = OVERLAPPED { hEvent: self.done.0, ..Default::default() };
        &mut *self.about
    }

    /// Anula e espera que o Windows deixe de usar a memória.
    pub fn cancel(&mut self, pipe: HANDLE) {
        if std::mem::take(&mut self.pending) {
            let mut moved = 0;
            // SAFETY: a operação é desta estrutura, que continua viva até a chamada voltar.
            unsafe {
                CancelIoEx(pipe, &*self.about);
                GetOverlappedResult(pipe, &*self.about, &mut moved, 1);
            }
        }
    }

    /// Acabou a tempo? `None`: passou o prazo, ou `stop` deu sinal.
    pub fn wait(&self, stop: HANDLE, patience: Option<Duration>) -> Waited {
        let millis = patience.map_or(INFINITE, |patience| patience.as_micros().div_ceil(1000).min(60_000) as u32);
        let all = [self.done.0, stop];
        // SAFETY: dois identificadores abertos.
        match unsafe { WaitForMultipleObjects(2, all.as_ptr(), 0, millis) } {
            WAIT_OBJECT_0 => Waited::Done,
            one if one == WAIT_OBJECT_0 + 1 => Waited::Stop,
            _ => Waited::Late,
        }
    }
}

pub enum Waited {
    Done,
    Stop,
    Late,
}
