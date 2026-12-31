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

/// Numa projeção é ao contrário: as teclas que o Windows de quem mostra faria suas (Windows, Print
/// Screen, Alt+Tab…) apanham-se antes dele e vão para a origem. Alt+F4 fica: fecha a janela, que é
/// uma das saídas. Ctrl+Alt+Del nunca chega a um programa.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn system_takes(code: u16, ctrl: bool, alt: bool) -> bool {
    const PRINT: u16 = 99;
    // Fechar, abrir janela e separador, que o navegador guarda para si.
    const BROWSER: [u16; 3] = [17, 49, 20];
    META.contains(&code) || code == PRINT || code == TAB && alt || code == ESC && (alt || ctrl) || ctrl && !alt && BROWSER.contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projection_takes_what_the_system_would_keep_and_leaves_the_exits() {
        assert!(system_takes(125, false, false) && system_takes(126, true, false) && system_takes(99, false, false));
        assert!(system_takes(TAB, false, true) && system_takes(ESC, true, false) && system_takes(ESC, false, true));
        assert!(system_takes(17, true, false));
        // A Esc sozinha é da página (mantida, sai da projeção); Alt+F4 fecha a janela.
        assert!(!system_takes(ESC, false, false) && !system_takes(62, false, true));
        // AltGr é Ctrl com Alt: escrever não é apanhado.
        assert!(!system_takes(17, true, true) && !system_takes(TAB, false, false) && !system_takes(102, false, false));
    }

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
