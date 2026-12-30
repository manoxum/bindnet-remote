//! A seta de quem é controlado: a extensão pinta-a (e repõe-na se o agente sair).
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc::UnboundedSender;

use super::tell_shell;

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
