//! Alguém mexeu neste computador desde que o pedido apareceu? O Windows só diz quando foi a última entrada, sem dizer de
//! quem: conta como local a que não for deste ajudante, também a de outro programa de acesso remoto. Para o PIN não conta o
//! rato que outro ajudante moveu (`moves`).
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

use super::moves::{self, Moves};
use crate::windows::log;

/// O relógio do Windows anda aos saltos de 16 ms, e a entrada injetada pode levar a hora do salto seguinte.
pub(super) const SLACK: u32 = 32;

#[derive(Default)]
pub(super) struct Local {
    /// A hora a partir da qual conta; `None`: não se está a ver.
    since: Option<u32>,
    /// Quando se injetou pela última vez.
    injected: Option<u32>,
    /// Fica assim até o pedido fechar: o ajudante é um por pedido.
    touched: bool,
}

/// Quem mexeu há menos do que isto ainda pode estar ali, a pensar ou a meio de escrever.
const RECENT: u32 = 10_000;

/// O contador dá a volta ao fim de 49 dias.
pub(super) fn newer(one: u32, other: u32) -> bool {
    one.wrapping_sub(other) as i32 > 0
}

impl Local {
    /// `true`: ficou preso agora.
    fn see(&mut self, last: Option<u32>) -> bool {
        let before = self.touched;
        // Não se sabendo, conta como local.
        self.touched |= self.since.is_some_and(|since| last.is_none_or(|last| newer(last, since)));
        self.touched && !before
    }

    /// Começa de novo, já a contar com quem mexeu há pouco. O que este ajudante injetou no PIN anterior não é ninguém.
    fn restart(&mut self, now: u32) {
        let recent = now.wrapping_sub(RECENT);
        let ours = self.injected.map(|at| at.wrapping_add(SLACK)).filter(|at| newer(*at, recent));
        *self = Self { since: Some(ours.unwrap_or(recent)), injected: self.injected, touched: false };
    }

    /// O que se acabou de injetar não é local.
    fn own(&mut self, now: u32) {
        self.since = self.since.map(|_| now.wrapping_add(SLACK));
        self.injected = Some(now);
    }
}

static STATE: Mutex<Local> = Mutex::new(Local { since: None, injected: None, touched: false });

/// O que os ajudantes desta sessão dizem uns aos outros, e se este é dos que movem ou dos que leem.
static MOVES: OnceLock<(&Moves, bool)> = OnceLock::new();

/// Com o ecrã bloqueado. `moves`: injeta pela borda. Sem isto, qualquer entrada conta como alguém.
pub fn share(session: u32, moves: bool) {
    match moves::shared(session) {
        Ok(shared) => _ = MOVES.set((shared, moves)),
        Err(problem) => log::line(&format!("rato pela borda: {problem}")),
    }
}

fn state() -> MutexGuard<'static, Local> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn last() -> Option<u32> {
    let mut about = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: a estrutura é nossa e leva o seu tamanho.
    (unsafe { GetLastInputInfo(&mut about) } != 0).then_some(about.dwTime)
}

/// Vê, e regista uma só vez que ficou preso: só o tempo, para se saber se a folga chega.
fn check(state: &mut Local) {
    let last = match MOVES.get() {
        // Lê-se primeiro a hora e só depois o que os outros disseram: ao contrário, um movimento a meio parecia alguém.
        Some((shared, false)) => last().map(|last| shared.without(last)),
        _ => last(),
    };
    if state.see(last) {
        let after = match last.zip(state.injected) {
            Some((last, injected)) => format!("{} ms depois da última injeção", last.wrapping_sub(injected)),
            None => "sem injeção antes".into(),
        };
        log::line(&format!("mexeram neste computador, a projeção deixa de responder ({after})"));
    }
}

/// Começar a ver, já com o pedido à frente. O que houve antes é de quem o abriu. `again`: o ajudante anterior deste
/// pedido fechou com um bloqueio, e quem bloqueou ou desbloqueou mexeu cá.
pub fn begin(again: bool) {
    let mut state = state();
    // SAFETY: sem argumentos.
    state.since.get_or_insert(unsafe { GetTickCount() });
    state.touched |= again;
    if again {
        log::line("ver na projeção: este pedido já tinha tido um ajudante, daqui em diante só se recusa");
    }
}

/// Para cada PIN que chega.
pub fn restart() {
    // SAFETY: sem argumentos.
    state().restart(unsafe { GetTickCount() });
}

pub fn touched() -> bool {
    let mut state = state();
    check(&mut state);
    state.touched
}

/// Injeta; `moving`: só o cursor. Vê-se antes, para o que é daqui não esconder o que já era de outro, e ninguém vê a meio.
pub(super) fn own<T>(moving: bool, inject: impl FnOnce() -> T) -> T {
    let mut state = state();
    if state.since.is_some() {
        check(&mut state);
    }
    let tells = MOVES.get().filter(|(_, moves)| *moves).map(|(shared, _)| shared);
    // SAFETY: sem argumentos.
    let now = || unsafe { GetTickCount() };
    if let Some(shared) = tells {
        shared.before(last(), now());
    }
    let done = inject();
    if let Some(shared) = tells {
        shared.after(moving, now());
    }
    state.own(now());
    done
}

#[cfg(test)]
mod tests;
