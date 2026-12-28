//! Uma captura de ecrã do Mutter: a sessão, o fluxo e o nó do PipeWire que ele entrega.
use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result};
use futures_util::StreamExt;
use zbus::proxy::SignalStream;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

use super::{proxy, root};

const SERVICE: &str = "org.gnome.Mutter.ScreenCast";
/// Ponteiro desenhado na imagem.
const EMBEDDED: u32 = 1;

pub struct Cast {
    /// A sessão dura enquanto esta ligação ao D-Bus estiver aberta.
    pub session: Proxy<'static>,
    pub stream: Proxy<'static>,
    added: SignalStream<'static>,
}

impl Cast {
    /// Um monitor deste computador, numa sessão que a de controle remoto `remote` arranca.
    pub async fn monitor(bus: &Connection, remote: &str, connector: &str) -> Result<Cast> {
        let session = session(bus, HashMap::from([("remote-desktop-session-id", Value::from(remote))])).await?;
        let options = HashMap::from([("cursor-mode", Value::from(EMBEDDED))]);
        let stream = session.call("RecordMonitor", &(connector, options)).await?;
        Cast::listen(bus, session, stream).await
    }

    /// Uma só janela deste computador (`id` do Mutter), já a correr.
    pub async fn window(id: u64) -> Result<Cast> {
        let bus = Connection::session().await?;
        let session = session(&bus, HashMap::new()).await?;
        let options = HashMap::from([("window-id", Value::from(id)), ("cursor-mode", Value::from(EMBEDDED))]);
        let stream = session.call("RecordWindow", &(options,)).await?;
        let cast = Cast::listen(&bus, session, stream).await?;
        cast.session.call::<_, _, ()>("Start", &()).await?;
        Ok(cast)
    }

    /// Um monitor virtual novo.
    pub async fn virtual_screen() -> Result<Cast> {
        let bus = Connection::session().await?;
        let session = session(&bus, HashMap::new()).await?;
        let options = HashMap::from([("cursor-mode", Value::from(EMBEDDED))]);
        let stream = session.call("RecordVirtual", &(options,)).await?;
        Cast::listen(&bus, session, stream).await
    }

    /// Antes de arrancar: o sinal com o nó só é dito uma vez.
    async fn listen(bus: &Connection, session: Proxy<'static>, path: OwnedObjectPath) -> Result<Cast> {
        let stream = proxy(bus, SERVICE, path, "org.gnome.Mutter.ScreenCast.Stream").await?;
        let added = stream.receive_signal("PipeWireStreamAdded").await?;
        Ok(Cast { session, stream, added })
    }

    /// O nó do PipeWire, depois de a sessão arrancar.
    pub async fn node(&mut self) -> Result<u32> {
        let signal = tokio::time::timeout(Duration::from_secs(5), self.added.next()).await.context("o GNOME não entregou a imagem")?;
        Ok(signal.context("o GNOME fechou a captura")?.body().deserialize()?)
    }

    /// Tamanho em píxeis lógicos, se o GNOME o disser.
    pub async fn size(&self) -> Option<(i32, i32)> {
        let mut parameters: HashMap<String, OwnedValue> = self.stream.get_property("Parameters").await.ok()?;
        <(i32, i32)>::try_from(parameters.remove("size")?).ok()
    }
}

async fn session(bus: &Connection, properties: HashMap<&str, Value<'_>>) -> Result<Proxy<'static>> {
    let cast = root(bus, SERVICE, "/org/gnome/Mutter/ScreenCast").await?;
    let path: OwnedObjectPath = cast.call("CreateSession", &(properties,)).await?;
    Ok(proxy(bus, SERVICE, path, "org.gnome.Mutter.ScreenCast.Session").await?)
}
