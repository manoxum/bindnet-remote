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
use super::mutter::{self, End, route};
use crate::input::edge::borders::Borders;

const RETRY: Duration = Duration::from_secs(5);

/// Captura até o canal de pedidos fechar. Pelo portal, o sistema pergunta à pessoa na primeira borda.
pub async fn capture(mut requests: UnboundedReceiver<Grab>, inputs: UnboundedSender<Input>) {
    let mut edges = Borders::default();
    let mut found = jumps::watch();
    let mut held = false;
    loop {
        if std::mem::take(&mut held) {
            if !asked_again(&mut requests, &mut edges).await {
                return;
            }
        } else {
            tokio::select! {
                request = requests.recv() => match request {
                    None => return,
                    Some(Grab::Edges(wanted)) => edges = wanted,
                    Some(_) => {}
                },
                Ok(()) = found.changed() => {}
            }
        }
        while !edges.is_empty() || !found.borrow().is_empty() {
            match serve(&mut requests, &inputs, &mut edges).await {
                Ok(()) => return,
                Err(problem) => {
                    let _ = inputs.send(Input::Deactivated);
                    let _ = inputs.send(unable(&problem));
                    // Uma recusa vale até a pessoa mudar alguma coisa: não se volta a perguntar.
                    if refused(&problem) {
                        break;
                    }
                    // «Parar» no GNOME ou autorização retirada: só volta com um pedido novo.
                    if mutter::by_choice(&problem) {
                        held = true;
                        break;
                    }
                    sleep(RETRY).await;
                    // Revogada com o ecrã bloqueado: o portal não pergunta sem ninguém pedir.
                    if mutter::locked_out(&problem) && !route::direct() {
                        let _ = inputs.send(unable(&End::Revoked.into()));
                        held = true;
                        break;
                    }
                }
            }
        }
    }
}

fn unable(problem: &anyhow::Error) -> Input {
    Input::Problem(format!("Não é possível captar o rato e o teclado: {}", explain(problem)))
}

/// Espera por um pedido novo: «Retomar», ou outras bordas a levar o rato. Soltar ou suspender não conta.
async fn asked_again(requests: &mut UnboundedReceiver<Grab>, edges: &mut Borders) -> bool {
    while let Some(request) = requests.recv().await {
        let new = match request {
            Grab::Again => true,
            Grab::Edges(wanted) => std::mem::replace(edges, wanted).sides != edges.sides,
            Grab::Release(_) | Grab::Suspend(_) => false,
        };
        if new {
            return true;
        }
    }
    false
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
        Some(ashpd::Error::Response(_)) => "a permissão foi recusada. Carregue em «Retomar», no programa Bindnet, para o sistema perguntar outra vez.".into(),
        Some(ashpd::Error::PortalNotFound(_)) => "este ambiente de trabalho não tem o portal necessário (GNOME 45+ ou KDE Plasma 6.1+).".into(),
        _ => format!("{problem:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::frames::Side;

    #[tokio::test]
    async fn after_being_stopped_only_new_borders_count() {
        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let mut edges = Borders::from(vec![Side::Right]);
        for request in [Grab::Release(None), Grab::Suspend(false), Grab::Edges(edges.clone())] {
            send.send(request).unwrap();
        }
        send.send(Grab::Edges(Borders::default())).unwrap();
        assert!(asked_again(&mut requests, &mut edges).await && edges.is_empty());
        send.send(Grab::Again).unwrap();
        assert!(asked_again(&mut requests, &mut edges).await, "«Retomar» conta mesmo sem bordas");
        drop(send);
        assert!(!asked_again(&mut requests, &mut edges).await);
    }
}
