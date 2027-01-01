//! Um ajudante que se mantém pronto enquanto for preciso: o das janelas de administrador e o do
//! ecrã bloqueado. Sai no fim de cada sessão e lança-se outro.
use std::time::{Duration, Instant};

use crate::windows::system::Handle;
use crate::windows::{log, spawn};

pub struct Standing {
    what: &'static str,
    desktop: &'static str,
    child: Option<(u32, Handle)>,
    pause: Instant,
}

impl Standing {
    pub fn new(what: &'static str, desktop: &'static str) -> Self {
        Self { what, desktop, child: None, pause: Instant::now() }
    }

    /// `wanted`: há quem autorizar e razão para o ter; `ready`: pode-se lançar agora.
    pub fn tend(&mut self, session: u32, wanted: bool, ready: impl FnOnce() -> bool) {
        let ending = self.child.as_ref().and_then(|(_, process)| super::ended(process));
        if ending.is_some() || self.child.as_ref().is_some_and(|(its, _)| *its != session || !wanted) {
            super::stop(self.child.take());
        }
        // Acabou mal, por exemplo com o canal ocupado por outro programa: não se insiste sem parar.
        if ending.is_some_and(|code| code != 0) {
            self.pause = Instant::now() + Duration::from_secs(10);
        }
        if self.child.is_none() && wanted && Instant::now() >= self.pause && ready() {
            self.child = spawn::helper(session, self.what, self.desktop).inspect_err(|problem| log::once(problem)).ok().map(|process| (session, process));
            if self.child.is_none() {
                self.pause = Instant::now() + Duration::from_secs(10);
            }
        }
    }

    pub fn stop(mut self) {
        super::stop(self.child.take());
    }
}
