//! O botão injetado do destino: quando se carrega, o que se segura do nó enquanto isso, e como se
//! larga. Não passa pelo árbitro: um largar recusado lá deixava-o premido.
use super::into::discard;
use crate::dragout;
use crate::hub::{Event, Hub};
use crate::input::{Act, keys};
use crate::wire::frames::{BUTTON, MOTION, POINTER, read_code};

/// O sistema só começa um arrasto depois de o ponteiro andar com o botão premido.
const NUDGE: f32 = 16.0;

impl Hub {
    pub(super) fn start_landing(&mut self) {
        let free = |into: &&mut super::into::Into| into.wanted.is_some() && !into.preparing && into.pressed.is_none();
        let Some(into) = self.carry.into.as_mut().filter(free) else { return };
        let Some((_, files)) = &into.files else { return };
        let (node, events, ready) = (into.node.clone(), self.events.clone(), dragout::prepare(files.clone()));
        into.preparing = true;
        tokio::spawn(async move {
            let ready = ready.await;
            let _ = events.send(Event::DragReady { node, ready });
        });
    }

    pub(in crate::hub) fn drag_ready(&mut self, node: &str, ready: bool) {
        if !self.carry.into.as_ref().is_some_and(|into| into.node == node && into.preparing) {
            return;
        }
        // Só se carrega com o cursor ainda por cima da nossa janela: noutra era um clique a sério.
        if !ready || !self.may_carry(node) || !dragout::still_over() {
            eprintln!("atravessar o arrasto: não foi possível começá-lo aqui; nada foi largado");
            return self.cancel_any_landing();
        }
        let button = dragout::primary();
        let Some(into) = self.carry.into.as_mut() else { return };
        (into.preparing, into.pressed) = (false, Some(button));
        // Tudo de seguida: um largar do nó fica sempre depois, já com o ponteiro no sítio. O rolar
        // de zero impede que os dois movimentos se juntem num que não mexe.
        for act in [Act::Button(button, true), Act::Motion(NUDGE, 0.0), Act::Scroll(0, 0), Act::Motion(-NUDGE, 0.0)] {
            let _ = self.acts.send(act);
        }
    }

    /// Um gesto do nó com um arrasto a chegar. `true`: não se faz. Enquanto a origem se prepara o
    /// ponteiro não mexe. O largar dele larga aqui mesmo, antes de qualquer verificação.
    pub(in crate::hub) fn landing_takes(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if self.ghost_takes(node, kind, data) {
            return true;
        }
        let Some(into) = self.carry.into.as_ref().filter(|into| into.node == node && into.wanted.is_some()) else { return false };
        if into.preparing && matches!(kind, MOTION | POINTER) {
            return true;
        }
        let primary = |code| code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1;
        if kind != BUTTON || !read_code(data).is_some_and(|(code, down)| !down && primary(code)) {
            return false;
        }
        let Some(into) = self.carry.into.take() else { return false };
        match into.pressed {
            Some(button) => drop(self.acts.send(Act::Button(button, false))),
            None => {
                eprintln!("atravessar o arrasto: largado antes de os ficheiros chegarem; nada foi largado");
                self.carry.dead.add(into.batch);
            }
        }
        if let Some((root, _)) = into.files {
            discard(root, into.pressed.is_some());
        }
        false
    }

    /// Escape antes de largar o botão: o arrasto cancela-se em vez de entregar.
    pub(super) fn cancel_any_landing(&mut self) {
        let Some(into) = self.carry.into.take() else { return };
        self.carry.dead.add(into.batch);
        if let Some(button) = into.pressed {
            for act in [Act::Key(keys::ESCAPE, true), Act::Key(keys::ESCAPE, false), Act::Button(button, false)] {
                let _ = self.acts.send(act);
            }
        }
        if let Some((root, _)) = into.files {
            discard(root, false);
        }
    }
}
