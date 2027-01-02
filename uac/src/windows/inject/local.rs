//! Alguém mexeu neste computador desde que o pedido apareceu? O Windows só diz quando foi a última entrada, sem dizer de
//! quem: conta como local a que não for deste ajudante, também a de outro programa de acesso remoto.
use std::sync::{Mutex, MutexGuard};

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

use crate::windows::log;

/// O relógio do Windows anda aos saltos de 16 ms, e a entrada injetada pode levar a hora do salto seguinte.
const SLACK: u32 = 32;

#[derive(Default)]
pub(super) struct Local {
    /// A hora a partir da qual conta; `None`: não se está a ver.
    since: Option<u32>,
    /// Quando se injetou pela última vez.
    injected: Option<u32>,
    /// Fica assim até o pedido fechar: o ajudante é um por pedido.
    touched: bool,
}

/// O contador dá a volta ao fim de 49 dias.
fn newer(one: u32, other: u32) -> bool {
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

    /// O que se acabou de injetar não é local.
    fn own(&mut self, now: u32) {
        self.since = self.since.map(|_| now.wrapping_add(SLACK));
        self.injected = Some(now);
    }
}

static STATE: Mutex<Local> = Mutex::new(Local { since: None, injected: None, touched: false });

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
    let last = last();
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

/// Começa a contar de agora, esquecendo o que houve: para cada PIN que chega.
pub fn restart() {
    // SAFETY: sem argumentos.
    *state() = Local { since: Some(unsafe { GetTickCount() }), ..Local::default() };
}

pub fn touched() -> bool {
    let mut state = state();
    check(&mut state);
    state.touched
}

/// Injeta. Vê-se antes, para o que é daqui não esconder o que já era de outro, e ninguém vê a meio.
pub(super) fn own<T>(inject: impl FnOnce() -> T) -> T {
    let mut state = state();
    if state.since.is_some() {
        check(&mut state);
    }
    let done = inject();
    // SAFETY: sem argumentos.
    state.own(unsafe { GetTickCount() });
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_helper_did_not_inject_is_local() {
        let mut local = Local::default();
        local.see(Some(900));
        local.see(None);
        assert!(!local.touched, "ainda não se está a ver");
        local.since = Some(1000);
        local.see(Some(1000));
        local.own(2000);
        local.see(Some(2000 + SLACK));
        assert!(!local.touched, "é o que se injetou");
        assert!(local.see(Some(2001 + SLACK)), "diz-se quando fica preso");
        assert!(!local.see(Some(5000)), "e só uma vez");
        assert!(local.touched);
        local.own(9000);
        local.see(Some(9000));
        assert!(local.touched, "até o pedido fechar");
    }

    #[test]
    fn the_clock_wraps_and_doubt_is_local() {
        let mut local = Local { since: Some(u32::MAX - 5), ..Local::default() };
        local.see(Some(u32::MAX - 6));
        assert!(!local.touched);
        local.own(u32::MAX - 5);
        local.see(Some(10));
        assert!(!local.touched, "a folga passa a volta do relógio");
        local.see(Some(60));
        assert!(local.touched);
        let mut local = Local { since: Some(5), ..Local::default() };
        local.see(None);
        assert!(local.touched);
    }

    /// Só lê; o estado do processo não se mexe.
    #[test]
    fn windows_says_when_the_last_input_was() {
        assert!(last().is_some());
    }
}
