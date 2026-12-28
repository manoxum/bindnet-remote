//! Captura de um monitor pela API do GNOME, sem perguntar nada: só se usa sobre o monitor
//! virtual que a própria pessoa já autorizou.
use std::collections::HashMap;

use anyhow::{Context, Result};
use futures_util::StreamExt;
use tokio::task::JoinHandle;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

pub const DISPLAY: &str = "org.gnome.Mutter.DisplayConfig";
pub const PATH: &str = "/org/gnome/Mutter/DisplayConfig";
const CAST: &str = "org.gnome.Mutter.ScreenCast";
/// Ponteiro desenhado na imagem.
const EMBEDDED: u32 = 1;

pub type Properties = HashMap<String, OwnedValue>;
pub type Name = (String, String, String, String);
pub type Mode = (String, i32, i32, f64, f64, Vec<f64>, Properties);
pub type Monitor = (Name, Vec<Mode>, Properties);
pub type Logical = (i32, i32, f64, u32, bool, Vec<Name>, Properties);

/// Os monitores e a sua disposição, como o GNOME os descreve.
pub async fn state(bus: &Connection) -> Result<(u32, Vec<Monitor>, Vec<Logical>)> {
    let reply = bus.call_method(Some(DISPLAY), PATH, Some(DISPLAY), "GetCurrentState", &()).await?;
    let (serial, monitors, logical, _): (u32, Vec<Monitor>, Vec<Logical>, Properties) = reply.body().deserialize()?;
    Ok((serial, monitors, logical))
}

/// Ligações dos monitores virtuais que existem agora.
pub async fn virtual_monitors() -> Result<Vec<String>> {
    let (_, monitors, _) = state(&Connection::session().await?).await?;
    Ok(monitors.into_iter().map(|monitor| monitor.0.0).filter(|name| name.starts_with("Meta")).collect())
}

pub struct Mirror {
    /// Nó do PipeWire com a imagem.
    pub node: u32,
    session: OwnedObjectPath,
    /// A sessão dura enquanto esta ligação estiver aberta.
    bus: Connection,
    /// Espera pelo `Closed`: acabada, o nó já não é o deste monitor.
    closed: JoinHandle<()>,
}

impl Mirror {
    pub async fn open(monitor: &str) -> Result<Mirror> {
        let bus = Connection::session().await?;
        let cast = Proxy::new(&bus, CAST, "/org/gnome/Mutter/ScreenCast", CAST).await?;
        let path: OwnedObjectPath = cast.call("CreateSession", &(HashMap::<&str, Value>::new(),)).await?;
        let session = Proxy::new(&bus, CAST, path.clone(), "org.gnome.Mutter.ScreenCast.Session").await?;
        let options = HashMap::from([("cursor-mode", Value::from(EMBEDDED))]);
        let stream: OwnedObjectPath = session.call("RecordMonitor", &(monitor, options)).await?;
        let stream = Proxy::new(&bus, CAST, stream, "org.gnome.Mutter.ScreenCast.Stream").await?;
        let mut added = stream.receive_signal("PipeWireStreamAdded").await?;
        let mut closed = session.receive_signal("Closed").await?;
        session.call::<_, _, ()>("Start", &()).await?;
        let signal = tokio::time::timeout(std::time::Duration::from_secs(5), added.next()).await.context("o GNOME não entregou a imagem")?;
        let node = signal.context("o GNOME fechou a captura")?.body().deserialize()?;
        let closed = tokio::spawn(async move { drop(closed.next().await) });
        Ok(Mirror { node, session: path, bus, closed })
    }

    pub fn alive(&self) -> bool {
        !self.closed.is_finished()
    }

    /// Acaba a captura e espera pelo GNOME, em vez de lhe desaparecer a meio.
    pub async fn close(self) {
        let _ = self.bus.call_method(Some(CAST), &self.session, Some("org.gnome.Mutter.ScreenCast.Session"), "Stop", &()).await;
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        // O sinal segura a ligação, e com ela a sessão.
        self.closed.abort();
    }
}

/// Como o pipeline recebe a captura. Pela placa gráfica (DMABuf) o GNOME grava a imagem no
/// próprio desenho; pela memória grava só quando fica sem que fazer, e ao arrastar uma janela
/// nunca fica: nem ela nem o ponteiro chegavam ao telefone.
pub async fn convert(size: &str, monitor: bool) -> String {
    let gl = monitor && tokio::process::Command::new("gst-inspect-1.0").args(["--exists", "glupload"]).status().await.is_ok_and(|status| status.success());
    if gl { format!("glupload ! glcolorconvert ! gldownload ! video/x-raw,format=NV12,{size}") } else { format!("video/x-raw,{size}") }
}
