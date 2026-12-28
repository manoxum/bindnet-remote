//! Injetar e partilhar o ecrã numa sessão RemoteDesktop do próprio Mutter.
use anyhow::{Context, Result};
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

use super::super::session::Shared;
use super::{Cast, End, Watch, proxy, root};
use crate::wire::messages::Monitor;

pub const SERVICE: &str = "org.gnome.Mutter.RemoteDesktop";

pub struct Desktop {
    pub(super) session: Proxy<'static>,
    pub(super) cast: Option<Cast>,
    pub shared: Option<Shared>,
    watch: Watch,
}

impl Desktop {
    pub async fn open(screen: bool) -> Result<Desktop> {
        let bus = Connection::session().await?;
        let remote = root(&bus, SERVICE, "/org/gnome/Mutter/RemoteDesktop").await?;
        let path: OwnedObjectPath = remote.call("CreateSession", &()).await?;
        let session = proxy(&bus, SERVICE, path, "org.gnome.Mutter.RemoteDesktop.Session").await?;
        let mut closed = vec![session.receive_signal("Closed").await?];
        let mut cast = None;
        if screen {
            let id: String = session.get_property("SessionId").await?;
            let monitors = super::super::screens::monitors().await;
            let connector = &chosen(&monitors).context("o GNOME não disse que monitores há")?.name;
            let shown = Cast::monitor(&bus, &id, connector).await?;
            closed.push(shown.session.receive_signal("Closed").await?);
            cast = Some(shown);
        }
        session.call::<_, _, ()>("Start", &()).await?;
        let shared = match cast.as_mut() {
            Some(cast) => {
                let node = cast.node().await?;
                let (width, height) = cast.size().await.unwrap_or((1920, 1080));
                Some(Shared { node, width: width.into(), height: height.into() })
            }
            None => None,
        };
        Ok(Desktop { session, cast, shared, watch: Watch::over(closed) })
    }

    /// Como acabou sem o agente pedir: o sistema fechou-a ou a autorização foi retirada.
    pub fn ending(&self) -> impl Future<Output = Option<End>> + Send + use<> {
        self.watch.ending()
    }

    pub async fn close(&self) {
        self.watch.stop();
        let _ = self.session.call::<_, _, ()>("Stop", &()).await;
    }
}

/// O portal deixa a pessoa escolher; aqui é o principal, nunca um monitor virtual.
fn chosen(monitors: &[Monitor]) -> Option<&Monitor> {
    let real = || monitors.iter().filter(|monitor| !monitor.name.starts_with("Meta"));
    real().find(|monitor| monitor.primary).or_else(|| real().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_the_primary_screen() {
        let monitor = |name: &str, primary| Monitor { name: name.into(), x: 0, y: 0, width: 1, height: 1, primary };
        let all = [monitor("Meta-0", true), monitor("HDMI-1", false), monitor("eDP-1", true)];
        assert_eq!(chosen(&all).map(|m| m.name.as_str()), Some("eDP-1"));
        assert_eq!(chosen(&all[..2]).map(|m| m.name.as_str()), Some("HDMI-1"));
        assert!(chosen(&all[..1]).is_none());
    }
}
