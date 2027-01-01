//! Janela com o ecrã do outro nó: uma página local que o navegador descodifica com a placa
//! gráfica. Só abre com o segredo do endereço, que serve para uma janela.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::sync::mpsc::{Sender, UnboundedSender, error::TrySendError};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

pub use super::browser::open_window;
use crate::wire::frames::VIDEO;
pub use icon::set_icon;
pub use place::{STATES, WINDOW_STATE, place, place_at};
#[cfg(test)]
pub use upload::Staged;
pub use upload::{DROP_KEY, DROP_SENT, Dropped};

#[cfg(test)]
mod delay;
mod icon;
mod place;
mod serve;
mod sps;
#[cfg(test)]
mod tests;
mod upload;

const PAGE: &str = concat!(
    include_str!("../page/dock.html"),
    "<style>\n",
    include_str!("../page/dock.css"),
    "</style>\n",
    include_str!("../viewer.html"),
    include_str!("../page/wall.html"),
    include_str!("../crowd.html"),
    include_str!("../page/interact.html"),
    include_str!("../page/lock.html"),
    include_str!("../page/drop.html"),
    include_str!("../page/resize.html"),
    include_str!("../page/state.html"),
    include_str!("../page/blank.html"),
    include_str!("../page/leave.html")
);
/// Molduras à espera da janela, uns dez segundos: com mais, ela deixou de responder.
const WAITING: usize = 1500;

pub enum Event {
    Opened {
        node: String,
        window: u64,
        screen: Screen,
    },
    Frame {
        node: String,
        kind: u8,
        data: Vec<u8>,
    },
    Closed {
        node: String,
        window: u64,
    },
    /// Um ficheiro largado na janela, já na pasta de passagem.
    Dropped(Box<Dropped>),
}

/// Por onde se envia a uma janela aberta.
#[derive(Clone)]
pub struct Screen {
    frames: Sender<Message>,
    stuck: Arc<Notify>,
}

impl Screen {
    /// Uma janela só para ensaios, e o que lhe chega.
    #[cfg(test)]
    pub fn blank() -> (Screen, tokio::sync::mpsc::Receiver<Message>) {
        let (frames, shown) = tokio::sync::mpsc::channel(8);
        (Screen { frames, stuck: Arc::default() }, shown)
    }

    pub fn send(&self, kind: u8, data: &[u8]) {
        let mut message = [&[kind][..], data].concat();
        // Só as imagens completas levam SPS: bandeira, instante e a imagem.
        if kind == VIDEO
            && data.first() == Some(&1)
            && let Some(unit) = data.get(9..).and_then(sps::without_reordering)
        {
            message.truncate(10);
            message.extend(unit);
        }
        let message = Message::Binary(message.into());
        if let Err(TrySendError::Full(_)) = self.frames.try_send(message) {
            self.stuck.notify_one();
        }
    }
}

pub struct Viewer {
    port: u16,
    tickets: Tickets,
    launch: Launch,
    /// Quem pode deixar ficheiros, pelo segredo de cada janela aberta.
    grants: upload::Grants,
    /// Por onde entra o que vem das janelas; o Windows manda por aqui as teclas que apanha.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub events: UnboundedSender<Event>,
}

/// Segredo do endereço → nó, e até quando vale. Vai na linha de comandos do navegador, que outros
/// utilizadores do computador podem ler: não pode ficar à espera.
type Tickets = Arc<Mutex<HashMap<String, (String, Instant)>>>;

/// O tempo que o navegador tem para se ligar; um arranque a frio num computador lento cabe.
const TICKET_LIFE: Duration = Duration::from_secs(30);

/// Quem abre a janela num endereço. Os testes dão outro, para não abrirem o navegador da pessoa.
pub type Launch = fn(&str) -> Result<()>;

impl Viewer {
    pub async fn start(events: UnboundedSender<Event>, launch: Launch) -> Result<Viewer> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let viewer = Viewer { port: listener.local_addr()?.port(), tickets: Arc::default(), launch, grants: Arc::default(), events: events.clone() };
        let (tickets, port, grants) = (viewer.tickets.clone(), viewer.port, viewer.grants.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (tickets, events, grants) = (tickets.clone(), events.clone(), grants.clone());
                tokio::spawn(async move {
                    let _ = serve::answer(stream, port, tickets, grants, events).await;
                });
            }
        });
        Ok(viewer)
    }

    pub fn open(&self, node: &str, name: &str, monitor: bool) -> Result<()> {
        self.open_as(node, name, if monitor { "monitor" } else { "" })
    }

    /// A janela solta de outro nó: o modo no endereço escolhe o visor.
    pub fn open_shared(&self, node: &str, name: &str) -> Result<()> {
        self.open_as(node, name, "window")
    }

    /// O ecrã inteiro do nó, fixado num monitor deste computador («Projetar neste monitor»): só
    /// o visor nativo sabe escolher o monitor, por isso sem ele falha (ver `browser.rs`).
    pub fn open_projected(&self, node: &str, name: &str, monitor: &str) -> Result<()> {
        let escaped: String = monitor.bytes().map(|byte| format!("%{byte:02X}")).collect();
        self.open_as(node, name, &format!("project/{escaped}"))
    }

    fn open_as(&self, node: &str, name: &str, mode: &str) -> Result<()> {
        let secret = upload::secret()?;
        let title: String = format!("{}{name}", crate::appwindow::protocol::VIEWER_MARK).bytes().map(|byte| format!("%{byte:02X}")).collect();
        let now = Instant::now();
        {
            let mut tickets = self.tickets.lock().unwrap();
            tickets.retain(|_, (_, until)| *until > now);
            tickets.insert(secret.clone(), (node.into(), now + TICKET_LIFE));
        }
        (self.launch)(&format!("http://127.0.0.1:{}/#{secret}/{title}/{mode}", self.port))
    }
}
