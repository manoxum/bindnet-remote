//! Teclas que não se deixam ir para uma janela solta: as que saem dela para o resto do sistema.
use std::collections::BTreeSet;

const ESC: u16 = 1;
const TAB: u16 = 15;
const CTRL: [u16; 2] = [29, 97];
const ALT: [u16; 2] = [56, 100];
const META: [u16; 2] = [125, 126];
const DELETE: u16 = 111;

#[derive(Default)]
pub struct Keys(BTreeSet<u16>);

impl Keys {
    /// Largar passa sempre: recusar deixava uma tecla premida.
    pub fn allows(&mut self, code: u16, down: bool) -> bool {
        if !down {
            self.0.remove(&code);
            return true;
        }
        let held = |any: [u16; 2]| any.iter().any(|key| self.0.contains(key));
        let leaves = META.contains(&code) || code == TAB && held(ALT) || code == ESC && (held(ALT) || held(CTRL)) || code == DELETE && held(ALT) && held(CTRL);
        if !leaves {
            self.0.insert(code);
        }
        !leaves
    }

    /// Tudo o que o outro diz ter premido (HELD): só passa se tudo puder ficar premido.
    pub fn held(&mut self, mut codes: Vec<u16>) -> bool {
        // Os modificadores primeiro: a ordem em que vêm não pode esconder um atalho.
        codes.sort_by_key(|code| !(CTRL.contains(code) || ALT.contains(code) || META.contains(code)));
        let mut next = Keys::default();
        let fits = codes.into_iter().all(|code| next.allows(code, true));
        if fits {
            *self = next;
        }
        fits
    }

    /// O visor largou tudo (perdeu o foco).
    pub fn release(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_that_leave_the_window_are_dropped() {
        let mut keys = Keys::default();
        assert!(!keys.allows(125, true) && keys.allows(125, false));
        assert!(keys.allows(TAB, true) && keys.allows(ESC, true));
        assert!(keys.allows(56, true) && !keys.allows(TAB, true) && !keys.allows(ESC, true));
        assert!(keys.allows(29, true) && !keys.allows(DELETE, true));
        keys.release();
        assert!(keys.allows(TAB, true));
    }
}
