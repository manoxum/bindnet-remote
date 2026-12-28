use std::os::unix::net::UnixStream;
use std::pin::pin;
use std::time::Duration;

use anyhow::{Context, Result};
use ashpd::desktop::input_capture::{Capabilities, CreateSessionOptions, InputCapture};
use futures_util::{Stream, StreamExt};
use reis::ei::{self, button::ButtonState, keyboard::KeyState};
use reis::event::{DeviceCapability, EiEvent};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::sleep;

mod grabber;

use super::super::{Grab, Input};
use super::layout::jumps;
use crate::input::edge::borders::Borders;
use grabber::Grabber;

const RETRY: Duration = Duration::from_secs(5);

/// Captura até o canal de pedidos fechar. O sistema pergunta à pessoa na primeira borda.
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

async fn serve(requests: &mut UnboundedReceiver<Grab>, inputs: &UnboundedSender<Input>, edges: &mut Borders) -> Result<()> {
    let portal = InputCapture::new().await?;
    let options = CreateSessionOptions::default().set_capabilities(Capabilities::Keyboard | Capabilities::Pointer);
    let (session, _) = portal.create_session(None, options).await?;
    let mut grabber = Grabber::new(&portal, session);
    let mut found = jumps::watch();
    let mut activated = pin!(portal.receive_activated().await?);
    let mut deactivated = pin!(portal.receive_deactivated().await?);
    let mut disabled = pin!(portal.receive_disabled().await?);
    let mut zones_changed = pin!(portal.receive_zones_changed().await?);
    let context = ei::Context::new(UnixStream::from(portal.connect_to_eis(&grabber.session, Default::default()).await?))?;
    let (_connection, mut events) =
        context.handshake_tokio("Bindnet", ei::handshake::ContextType::Receiver).await.ok().context("o sistema não deu os eventos")?;
    grabber.arrange(edges, inputs).await?;
    let _ = inputs.send(Input::Problem(String::new()));
    loop {
        tokio::select! {
            // Os eventos primeiro: são eles que não podem esperar.
            biased;
            event = events.next() => match event {
                Some(Ok(EiEvent::SeatAdded(seat))) => {
                    seat.seat.bind_capabilities(DeviceCapability::Pointer | DeviceCapability::Keyboard | DeviceCapability::Scroll | DeviceCapability::Button);
                    context.flush()?;
                }
                Some(Ok(EiEvent::Disconnected(_))) | Some(Err(_)) | None => anyhow::bail!("o sistema fechou a captura"),
                Some(Ok(event)) => if let Some(input) = translate(event) { let _ = inputs.send(input); },
            },
            Some(signal) = activated.next() => grabber.activated(signal, inputs).await?,
            Ok(()) = found.changed() => grabber.arrange(edges, inputs).await?,
            Some(_) = deactivated.next() => if grabber.forget() { let _ = inputs.send(Input::Deactivated); },
            Some(_) = next(&mut disabled) => {
                grabber.forget();
                let _ = inputs.send(Input::Deactivated);
                grabber.arrange(edges, inputs).await?;
            }
            Some(_) = next(&mut zones_changed) => grabber.arrange(edges, inputs).await?,
            request = requests.recv() => match request {
                None => return Ok(()),
                Some(Grab::Edges(wanted)) => {
                    if wanted != *edges {
                        *edges = wanted;
                        grabber.arrange(edges, inputs).await?;
                    }
                }
                Some(Grab::Release(at)) => grabber.release(at).await?,
                Some(Grab::Suspend(on)) => grabber.suspend(on, edges).await?,
            },
        }
    }
}

async fn next<S: Stream + Unpin>(stream: &mut S) -> Option<S::Item> {
    stream.next().await
}

fn translate(event: EiEvent) -> Option<Input> {
    Some(match event {
        EiEvent::PointerMotion(motion) => Input::Motion(motion.dx, motion.dy),
        EiEvent::Button(button) => Input::Button(button.button as u16, button.state == ButtonState::Press),
        EiEvent::KeyboardKey(key) => Input::Key(key.key as u16, key.state == KeyState::Press),
        EiEvent::ScrollDiscrete(scroll) => Input::Scroll(scroll.discrete_dx, scroll.discrete_dy),
        // Um passo de roda são cerca de 15 píxeis de deslocamento contínuo.
        EiEvent::ScrollDelta(scroll) => Input::Scroll((scroll.dx * 8.0) as i32, (scroll.dy * 8.0) as i32),
        _ => return None,
    })
}
