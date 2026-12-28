//! Injetar e partilhar o ecrã numa sessão RemoteDesktop do próprio Mutter.
use anyhow::{Context, Result};
use tokio::task::AbortHandle;
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

use super::super::session::Shared;
use super::{Cast, proxy, root, route};
use crate::wire::messages::Monitor;

const SERVICE: &str = "org.gnome.Mutter.RemoteDesktop";

pub struct Desktop {
    pub(super) session: Proxy<'static>,
    pub(super) cast: Option<Cast>,
    pub shared: Option<Shared>,
    watch: AbortHandle,
}

impl Desktop {
    pub async fn open(screen: bool) -> Result<Desktop> {
        let bus = Connection::session().await?;
        let remote = root(&bus, SERVICE, "/org/gnome/Mutter/RemoteDesktop").await?;
        let path: OwnedObjectPath = remote.call("CreateSession", &()).await?;
        let session = proxy(&bus, SERVICE, path, "org.gnome.Mutter.RemoteDesktop.Session").await?;
        let mut cast = None;
        if screen {
            let id: String = session.get_property("SessionId").await?;
            let monitors = super::super::screens::monitors().await;
            let connector = &chosen(&monitors).context("o GNOME não disse que monitores há")?.name;
            cast = Some(Cast::monitor(&bus, &id, connector).await?);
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
        // Retirada a autorização, a sessão acaba sem esperar pelo fim de quem controla.
        let revocable = session.clone();
        let watch = tokio::spawn(async move {
            route::revoked().await;
            let _ = revocable.call::<_, _, ()>("Stop", &()).await;
        })
        .abort_handle();
        Ok(Desktop { session, cast, shared, watch })
    }

    pub async fn close(&self) {
        self.watch.abort();
        let _ = self.session.call::<_, _, ()>("Stop", &()).await;
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // Sem isto a tarefa mantinha a ligação, e com ela a sessão.
        self.watch.abort();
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
