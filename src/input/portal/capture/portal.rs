//! A captura pelo portal InputCapture.
use std::pin::pin;

use anyhow::Result;
use ashpd::desktop::input_capture::{Capabilities, CreateSessionOptions, InputCapture};
use futures_util::{Stream, StreamExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::super::super::{Grab, Input};
use super::super::layout::jumps;
use super::eis;
use super::grabber::Grabber;
use crate::input::edge::borders::Borders;

pub async fn serve(requests: &mut UnboundedReceiver<Grab>, inputs: &UnboundedSender<Input>, edges: &mut Borders) -> Result<()> {
    let portal = InputCapture::new().await?;
    let options = CreateSessionOptions::default().set_capabilities(Capabilities::Keyboard | Capabilities::Pointer);
    let (session, _) = portal.create_session(None, options).await?;
    let mut grabber = Grabber::new(&portal, session);
    let mut found = jumps::watch();
    let mut activated = pin!(portal.receive_activated().await?);
    let mut deactivated = pin!(portal.receive_deactivated().await?);
    let mut disabled = pin!(portal.receive_disabled().await?);
    let mut zones_changed = pin!(portal.receive_zones_changed().await?);
    let mut events = eis::connect(portal.connect_to_eis(&grabber.session, Default::default()).await?).await?;
    grabber.arrange(edges, inputs).await?;
    let _ = inputs.send(Input::Problem(String::new()));
    loop {
        tokio::select! {
            // Os eventos primeiro: são eles que não podem esperar.
            biased;
            event = events.stream.next() => eis::take(&events.context, event, inputs)?,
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
                Some(Grab::Again) => {}
            },
        }
    }
}

async fn next<S: Stream + Unpin>(stream: &mut S) -> Option<S::Item> {
    stream.next().await
}
