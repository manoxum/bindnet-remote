//! Captar o rato e o teclado deste computador: pela via direta do GNOME, quando foi
//! autorizada na instalação, ou pelo portal.
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::sleep;

pub(super) mod barriers;
pub(super) mod eis;
mod grabber;
mod portal;

use super::super::{Grab, Input};
use super::layout::jumps;
use super::mutter::{self, route};
use crate::input::edge::borders::Borders;

const RETRY: Duration = Duration::from_secs(5);

/// Captura até o canal de pedidos fechar. Pelo portal, o sistema pergunta à pessoa na primeira borda.
pub async fn capture(mut requests: UnboundedReceiver<Grab>, inputs: UnboundedSender<Input>) {
    let mut edges = Borders::default();
    let mut found = jumps::watch();
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                None => return,
                Some(Grab::Edges(wanted)) => edges = wanted,
                Some(_) => {}
            },
            Ok(()) = found.changed() => {}
        }
        while !edges.is_empty() || !found.borrow().is_empty() {
            match serve(&mut requests, &inputs, &mut edges).await {
                Ok(()) => return,
                Err(problem) => {
                    let _ = inputs.send(Input::Deactivated);
                    let _ = inputs.send(Input::Problem(format!("Não é possível captar o rato e o teclado: {}", explain(&problem))));
                    // Uma recusa vale até a pessoa mudar alguma coisa: não se volta a perguntar.
                    if refused(&problem) {
                        break;
                    }
                    sleep(RETRY).await;
                }
            }
        }
    }
}

async fn serve(requests: &mut UnboundedReceiver<Grab>, inputs: &UnboundedSender<Input>, edges: &mut Borders) -> anyhow::Result<()> {
    if route::direct() {
        match mutter::capture::Live::open(edges, inputs).await {
            Ok(live) => return live.serve(requests, inputs, edges).await,
            // Com o ecrã bloqueado espera-se; pelo portal o sistema voltava a perguntar.
            Err(problem) if mutter::inhibited(&problem) => return Err(problem),
            Err(problem) => route::failed("a captura", &problem),
        }
    }
    portal::serve(requests, inputs, edges).await
}

pub fn refused(problem: &anyhow::Error) -> bool {
    matches!(problem.downcast_ref(), Some(ashpd::Error::Response(_)))
}

pub fn explain(problem: &anyhow::Error) -> String {
    match problem.downcast_ref() {
        Some(ashpd::Error::Response(_)) => "a permissão foi recusada. Desligue e volte a ligar o controle para o sistema perguntar outra vez.".into(),
        Some(ashpd::Error::PortalNotFound(_)) => "este ambiente de trabalho não tem o portal necessário (GNOME 45+ ou KDE Plasma 6.1+).".into(),
        _ => format!("{problem:#}"),
    }
}
