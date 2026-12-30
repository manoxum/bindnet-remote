//! Os gestos de quem mostra a janela. Passam pelas mesmas verificações de todos os outros
//! (`gesture`): o que muda é só que o sistema os prende à janela, ou se deitam fora.
use tokio::time::Instant;

use crate::appwindow::origin::{Gesture, Route, is_release};
use crate::hub::Hub;
use crate::wire::frames::{BUTTON, HELD, KEY, POINTER, SCROLL, read_codes};

impl Hub {
    /// O destino mudou o tamanho da janela dele: muda-se a de cá, se ainda a puder controlar.
    pub(in crate::hub) fn resize_window(&mut self, node: &str, data: &[u8]) {
        let &[a, b, c, d] = data else { return };
        let mut gate = self.gate(node);
        gate.controls_me &= self.admits(node) && !self.room.crowded();
        if !gate.controls_me || !gate.screen || self.window_share.origin.window_of(node).flatten().is_none() {
            return;
        }
        if let Some(shared) = &mut self.window_share.shared {
            shared.target.resize(u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]));
        }
    }

    /// Um HELD que não se aplica na janela não pode esconder o que entretanto se largou.
    fn let_up(&mut self, node: &str, kind: u8, data: &[u8]) {
        let Some(peer) = self.peers.get(node).filter(|_| kind == HELD) else { return };
        for (kind, data) in peer.held.let_up(&read_codes(data)) {
            self.gesture(node, kind, &data);
        }
    }

    /// De quem só tem a janela emprestada: nada chega ao ecrã, e largar passa sempre.
    pub(in crate::hub) fn lent_gesture(&mut self, node: &str, kind: u8, data: &[u8]) {
        if !matches!(kind, POINTER | BUTTON | SCROLL | KEY | HELD) || self.refuses_now(kind) || self.window_gesture(node, kind, data) {
            return;
        }
        self.let_up(node, kind, data);
        if is_release(kind, data) {
            self.gesture(node, kind, data);
        }
    }

    /// Diz se o gesto já ficou tratado (feito na janela ou deitado fora).
    pub(in crate::hub) fn window_gesture(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if self.window_share.origin.window_of(node).is_none() {
            return false;
        }
        let mut gate = self.gate(node);
        // O ponteiro é um só: com mais alguém a controlar, a janela não se mexe.
        gate.controls_me &= self.admits(node) && !self.room.crowded();
        match self.window_share.origin.route(node, kind, data, gate) {
            Route::Screen => false,
            Route::Drop => {
                self.let_up(node, kind, data);
                true
            }
            Route::Window(_, gesture) => {
                // Sem janela a que o prender, um largar segue como qualquer outro.
                let Some(shared) = &mut self.window_share.shared else { return !is_release(kind, data) };
                self.room.unplace(node);
                let pressed = self.peers.get(node).is_some_and(|peer| peer.held.buttons());
                // Passar por cima sem premir não mexe o ponteiro de quem está aqui: só o arrasto.
                let hover = kind == POINTER && !pressed;
                // O clique e a roda precisam do ponteiro no sítio do visor: empresta-se e devolve-se.
                if !pressed
                    && matches!(gesture, Gesture::Button(_, true) | Gesture::Scroll(..))
                    && let Some((x, y)) = self.window_share.origin.pointed()
                {
                    shared.target.borrow();
                    if let Some(act) = shared.target.take(Gesture::Point(x, y)) {
                        let _ = self.acts.send(act);
                    }
                }
                let act = if hover { None } else { shared.target.take(gesture) };
                if kind != POINTER {
                    // Largar segue sempre, também se a janela já não se souber onde está.
                    if act.is_some() || is_release(kind, data) {
                        self.gesture(node, kind, data);
                    } else {
                        self.let_up(node, kind, data);
                    }
                    let still = self.peers.get(node).is_some_and(|peer| peer.held.buttons());
                    if matches!(kind, BUTTON | SCROLL | HELD)
                        && !still
                        && let Some(shared) = &mut self.window_share.shared
                    {
                        shared.target.give_back();
                    }
                    return true;
                }
                // Apontar: onde o sistema não o faz ele próprio, devolve o que há a fazer.
                if let Some(act) = act {
                    let _ = self.acts.send(act);
                }
                // Conta como controlo a decorrer, para os ficheiros lhe darem a vez.
                if let Some(peer) = self.peers.get_mut(node) {
                    peer.last_gesture = Some(Instant::now());
                    peer.links.used();
                    self.pilot.suspend(true);
                }
                true
            }
        }
    }
}
