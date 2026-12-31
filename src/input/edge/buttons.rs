//! O estado verdadeiro dos botões no Windows. Um largar que o gancho engole (o rato está noutro
//! computador) nunca chega ao sistema: `GetAsyncKeyState` fica a dizer «premido» até outro clique, e a
//! borda, as faixas e as portas acreditavam. O gancho vê sempre o botão físico: é ele que manda.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Default)]
pub struct Buttons {
    /// Vistos a subir, sem descer depois.
    lifted: AtomicU8,
    /// Vistos a descer pelo sistema, que ainda não os viu subir.
    system: AtomicU8,
    /// Vistos a descer, sem subir depois: a prova de que o «premido» é verdadeiro.
    held: AtomicU8,
}

impl Buttons {
    pub const fn new() -> Buttons {
        Buttons { lifted: AtomicU8::new(0), system: AtomicU8::new(0), held: AtomicU8::new(0) }
    }

    /// Um botão (um bit cada) visto pelo gancho; `swallowed`: não chega ao sistema.
    /// `true`: o sistema ficou a julgá-lo premido, e há que lhe entregar o largar.
    pub fn seen(&self, bit: u8, down: bool, swallowed: bool) -> bool {
        if down {
            self.held.fetch_or(bit, Ordering::Relaxed);
            self.lifted.fetch_and(!bit, Ordering::Relaxed);
            if !swallowed {
                self.system.fetch_or(bit, Ordering::Relaxed);
            }
            return false;
        }
        self.held.fetch_and(!bit, Ordering::Relaxed);
        self.lifted.fetch_or(bit, Ordering::Relaxed);
        self.system.fetch_and(!bit, Ordering::Relaxed) & bit != 0 && swallowed
    }

    /// O gancho viu um botão a descer que ainda não subiu. Só para o registo.
    pub fn witnessed(&self) -> bool {
        self.held.load(Ordering::Relaxed) != 0
    }

    /// Está mesmo premido? `system`: o que o sistema diz.
    pub fn down(&self, bit: u8, system: bool) -> bool {
        system && self.lifted.load(Ordering::Relaxed) & bit == 0
    }
}

use crate::wire::frames::Side;

impl super::Visit {
    /// Quanto o movimento se dirige à porta por onde se entrou (negativo: afasta-se).
    pub fn toward(&self, dx: f64, dy: f64) -> f64 {
        match self.door {
            Side::Left => -dx,
            Side::Right => dx,
            Side::Top => -dy,
            Side::Bottom => dy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Buttons;

    #[test]
    fn a_swallowed_release_is_not_left_pressed() {
        let buttons = Buttons::new();
        // Premido aqui, o rato foi para o outro computador e foi largado lá.
        assert!(!buttons.seen(1, true, false));
        assert!(buttons.seen(1, false, true), "o sistema tem de o ver subir");
        assert!(!buttons.down(1, true), "mesmo que o largar não chegue (janela de administrador)");
        // O botão de outro nó (injetado) volta a contar.
        buttons.seen(1, true, false);
        assert!(buttons.down(1, true));
        assert!(!buttons.seen(1, false, false), "um largar que passa não se repete");
    }

    #[test]
    fn a_press_the_system_never_saw_needs_no_release() {
        let buttons = Buttons::new();
        assert!(!buttons.seen(2, true, true));
        assert!(!buttons.seen(2, false, true));
        assert!(!buttons.witnessed(), "sem botão descido, um «premido» do sistema é suspeito");
        assert!(buttons.down(1, true), "o outro botão não muda");
    }
}
