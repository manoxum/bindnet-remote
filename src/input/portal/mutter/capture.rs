//! A captura numa sessão InputCapture do próprio Mutter.
use anyhow::Result;
use futures_util::StreamExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use zbus::Connection;
use zbus::proxy::SignalStream;
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

use super::super::super::{Grab, Input};
use super::super::capture::eis;
use super::super::layout::jumps;
use super::grabber::Grabber;
use super::{proxy, root, route};
use crate::input::edge::borders::Borders;

const SERVICE: &str = "org.gnome.Mutter.InputCapture";
const KEYBOARD_AND_POINTER: u32 = 3;

pub struct Live {
    grabber: Grabber,
    events: eis::Events,
    activated: SignalStream<'static>,
    deactivated: SignalStream<'static>,
    zones_changed: SignalStream<'static>,
    closed: SignalStream<'static>,
}

impl Live {
    /// Abre e arma as barreiras; se falhar, a sessão sai com a ligação e há os portais.
    pub async fn open(edges: &Borders, inputs: &UnboundedSender<Input>) -> Result<Live> {
        let bus = Connection::session().await?;
        let capture = root(&bus, SERVICE, "/org/gnome/Mutter/InputCapture").await?;
        let path: OwnedObjectPath = capture.call("CreateSession", &(KEYBOARD_AND_POINTER,)).await?;
        let session = proxy(&bus, SERVICE, path, "org.gnome.Mutter.InputCapture.Session").await?;
        let activated = session.receive_signal("Activated").await?;
        let deactivated = session.receive_signal("Deactivated").await?;
        let zones_changed = session.receive_signal("ZonesChanged").await?;
        let closed = session.receive_signal("Closed").await?;
        let socket: OwnedFd = session.call("ConnectToEIS", &()).await?;
        let events = eis::connect(socket.into()).await?;
        let mut grabber = Grabber::new(session);
        grabber.arrange(edges, inputs).await?;
        let _ = inputs.send(Input::Problem(String::new()));
        Ok(Live { grabber, events, activated, deactivated, zones_changed, closed })
    }

    pub async fn serve(mut self, requests: &mut UnboundedReceiver<Grab>, inputs: &UnboundedSender<Input>, edges: &mut Borders) -> Result<()> {
        let result = self.run(requests, inputs, edges).await;
        let _ = self.grabber.session.call::<_, _, ()>("Close", &()).await;
        result
    }

    async fn run(&mut self, requests: &mut UnboundedReceiver<Grab>, inputs: &UnboundedSender<Input>, edges: &mut Borders) -> Result<()> {
        let mut found = jumps::watch();
        let mut revoked = std::pin::pin!(route::revoked());
        loop {
            tokio::select! {
                // Os eventos primeiro: são eles que não podem esperar.
                biased;
                event = self.events.stream.next() => eis::take(&self.events.context, event, inputs)?,
                Some(signal) = self.activated.next() => self.grabber.activated(signal.body().deserialize()?, inputs).await?,
                Ok(()) = found.changed() => self.grabber.arrange(edges, inputs).await?,
                Some(signal) = self.deactivated.next() => if self.grabber.deactivated(signal.body().deserialize()?) {
                    // O Mutter não diz que desligou a captura: arma-se de novo.
                    let _ = inputs.send(Input::Deactivated);
                    self.grabber.arrange(edges, inputs).await?;
                },
                Some(_) = self.zones_changed.next() => self.grabber.arrange(edges, inputs).await?,
                Some(_) = self.closed.next() => anyhow::bail!("o sistema fechou a captura"),
                () = &mut revoked => anyhow::bail!("a autorização direta do GNOME foi retirada"),
                request = requests.recv() => match request {
                    None => return Ok(()),
                    Some(Grab::Edges(wanted)) => {
                        if wanted != *edges {
                            *edges = wanted;
                            self.grabber.arrange(edges, inputs).await?;
                        }
                    }
                    Some(Grab::Release(at)) => self.grabber.release(at).await?,
                    Some(Grab::Suspend(on)) => self.grabber.suspend(on, edges).await?,
                },
            }
        }
    }
}
