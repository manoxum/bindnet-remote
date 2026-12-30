//! A seta de quem é controlado: a extensão pinta-a (e repõe-na se o agente sair).
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc::UnboundedSender;

use super::{state, tell_shell};

static WORN: AtomicBool = AtomicBool::new(false);

/// Chamado a cada gesto de quem controla: sem mudança custa só uma leitura.
pub fn pointer(worn: bool) {
    if WORN.load(Ordering::Relaxed) != worn && WORN.swap(worn, Ordering::Relaxed) != worn {
        tell_shell(order(worn));
    }
}

/// A extensão que se liga a meio de um controle também pinta.
pub(super) fn greet(shell: &UnboundedSender<String>) {
    if WORN.load(Ordering::Relaxed) {
        let _ = shell.send(order(true).into());
    }
}

fn order(worn: bool) -> &'static str {
    if worn { r#"{"c":"pointer","worn":true}"# } else { r#"{"c":"pointer","worn":false}"# }
}

/// A extensão desligou-se a meio: o arrasto não vai ter fim, e as barreiras têm de voltar.
pub(super) fn drag_forgotten() {
    let mut state = state();
    state.moving = None;
    state.dragging.send_replace(false);
}

/// Um botão injetado a pedido de outro nó: um arrasto assim não solta janelas.
pub fn remote_button(code: u16, down: bool) {
    let remote = &mut state().remote;
    remote.retain(|held| *held != code);
    if down {
        remote.push(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::frames::Side;

    #[test]
    fn losing_the_extension_mid_drag_gives_the_borders_back() {
        super::super::targets([Side::Left]);
        state().moving = Some((7, false));
        state().dragging.send_replace(true);
        drag_forgotten();
        assert!(state().moving.is_none() && !*state().dragging.borrow() && !super::super::keeps(Side::Left));
    }
}
