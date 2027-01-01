//! O botão injetado do destino: quando se carrega, o que se segura do nó enquanto isso, e como se
//! larga. Não passa pelo árbitro: um largar recusado lá deixava-o premido.
use std::path::PathBuf;
use std::time::Duration;

use super::into::discard;
use super::note::note;
use crate::dragout;
use crate::dropzone::{self, Aim};
use crate::hub::{Event, Hub};
use crate::input::{Act, keys};
use crate::wire::frames::{BUTTON, MOTION, POINTER, SCROLL, read_code};

/// Mais do que isto depois de largar, a pessoa já está noutra coisa.
const LATE: Duration = Duration::from_secs(15);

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
        let why = match () {
            _ if !ready => Some("a origem não ficou pronta debaixo do ponteiro"),
            _ if !self.may_carry(node) => Some("o acordo, a permissão ou quem controla já não o deixam"),
            _ if !dragout::still_over() => Some("o ponteiro já não está sobre a janela própria"),
            _ => None,
        };
        if let Some(why) = why {
            note(&format!("o arrasto não se começou aqui, nada foi largado: {why}"));
            return self.cancel_any_landing();
        }
        let button = dragout::primary();
        let Some(into) = self.carry.into.as_mut() else { return };
        (into.preparing, into.pressed) = (false, Some(button));
        if into.resumed {
            note("arrasto retomado começado: a porta mostra o regresso");
            dropzone::resumed();
        }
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
        // Enquanto se arrasta para a aplicação, o ponteiro dele não mexe e não carrega; largar passa sempre.
        let presses = kind == BUTTON && read_code(data).is_some_and(|(_, down)| down);
        if self.carry.delivering.as_deref() == Some(node) && (matches!(kind, MOTION | POINTER | SCROLL) || presses) {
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
    pub(in crate::hub) fn cancel_any_landing(&mut self) {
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

impl Hub {
    /// Largados em cima de uma aplicação e já nas Transferências: arrastam-se de lá para ela. Sem o
    /// poder fazer, ficam onde estão. `None`: o arrasto acabou.
    pub(in crate::hub) fn deliver(&mut self, found: Option<(String, Aim, Vec<PathBuf>)>) {
        let Some((node, aim, paths)) = found else { return self.carry.delivering = None };
        let Some(paths) = self.through_window(&aim, paths) else { return };
        if let Some(why) = self.delivery_refusal(&node, &aim, &paths) {
            return note(why);
        }
        self.carry.delivering = Some(node);
        let (events, done) = (self.events.clone(), dragout::deliver(paths, aim, self.acts.clone()));
        tokio::spawn(async move {
            match done.await {
                Ok(()) => note("arrasto para a aplicação feito (os ficheiros ficam também nas Transferências)"),
                Err(why) => note(why),
            }
            let _ = events.send(Event::Deliver(None));
        });
    }

    /// Os mesmos acordos e permissões de sempre, vistos de novo no momento de carregar.
    fn delivery_refusal(&self, node: &str, aim: &Aim, paths: &[PathBuf]) -> Option<&'static str> {
        if let Some(why) = self.land_refusal(node, aim.local) {
            return Some(why);
        }
        let drives = self.peers.get(node).is_some_and(|peer| peer.node.drives_me());
        match () {
            _ if paths.is_empty() => Some("não há ficheiros guardados para arrastar"),
            _ if aim.since.elapsed() > LATE => Some("os ficheiros demoraram a chegar: ficam nas Transferências"),
            _ if self.carry.into.is_some() || self.carry.delivering.is_some() => Some("há outro arrasto a meio: ficam nas Transferências"),
            _ if !aim.local && !drives => Some("o nó deixou de mandar neste computador: ficam nas Transferências"),
            _ if !aim.local && self.session.locks.held(node) => Some("sessão trancada: ficam nas Transferências"),
            // No Windows o botão injetado não pede licença; no GNOME vai pela sessão que o sistema deu.
            _ if !cfg!(windows) && !self.ready => Some("sem a permissão do sistema para mexer aqui: ficam nas Transferências"),
            _ => None,
        }
    }
}
