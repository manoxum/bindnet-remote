use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use bindnet_p2p::home;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::sleep;

use crate::link::{Link, Set};
use crate::wire::frames::{HELLO, UDP_OFFER};
use crate::wire::messages::Greeting;
use attempt::Attempt;
pub use attempt::serve;

mod attempt;

/// Os dois extremos do canal TCP: por UDP fala-se só entre os mesmos.
pub type Ends = (SocketAddr, SocketAddr);

const FIRST_PAUSE: Duration = Duration::from_secs(5);
/// Uma rede que não deixa passar UDP raramente muda de ideias.
const MAX_PAUSE: Duration = Duration::from_secs(600);

/// Abre, ao lado de um canal TCP autenticado, outro por UDP entre os mesmos dois endereços.
pub struct Upgrade {
    messages: UnboundedSender<(u8, Vec<u8>)>,
}

/// Quem trata o que chega pelos canais de um nó.
pub trait Inbox: Send + Sync + 'static {
    fn receive(&self, from: &Arc<Link>, kind: u8, data: Vec<u8>);
    /// Um canal acabou.
    fn closed(&self);
}

impl Upgrade {
    /// Acaba sozinho quando o canal TCP fecha; o que já abriu por UDP continua.
    pub fn start(tcp: Arc<Link>, ends: Ends, links: Arc<Set>, inbox: Arc<impl Inbox>) -> Upgrade {
        let (messages, waiting) = unbounded_channel();
        let attempt = Attempt { tcp: tcp.clone(), ends, links, inbox };
        // A biblioteca QUIC só corre no fio dela (ver bindnet_p2p::home).
        home::spawn(async move {
            // Quem ligou por TCP propõe; o outro responde a cada proposta.
            match tcp.dialed {
                true => propose(attempt, waiting).await,
                false => respond(attempt, waiting).await,
            }
        });
        Upgrade { messages }
    }

    /// Trata HELLO, UDP_OFFER e UDP_ANSWER.
    pub fn receive(&self, kind: u8, data: &[u8]) {
        let _ = self.messages.send((kind, data.to_vec()));
    }
}

async fn next(waiting: &mut UnboundedReceiver<(u8, Vec<u8>)>, wanted: u8) -> Option<Vec<u8>> {
    loop {
        let (kind, data) = waiting.recv().await?;
        if kind == wanted {
            return Some(data);
        }
    }
}

async fn propose<I: Inbox>(attempt: Attempt<I>, mut waiting: UnboundedReceiver<(u8, Vec<u8>)>) {
    // Só se propõe a quem disse que sabe responder.
    loop {
        let Some(hello) = next(&mut waiting, HELLO).await else { return };
        if serde_json::from_slice::<Greeting>(&hello).is_ok_and(|greeting| greeting.udp) {
            break;
        }
    }
    let mut pause = FIRST_PAUSE;
    while attempt.tcp.alive() {
        if !attempt.links.has_udp(&attempt.tcp) {
            match attempt.call(&mut waiting).await {
                Ok(session) => {
                    pause = FIRST_PAUSE;
                    attempt.join(session).await;
                }
                Err(problem) => {
                    eprintln!("{}: sem UDP, continua por TCP: {problem:#}", attempt.tcp.medium.name);
                    pause = (pause * 2).min(MAX_PAUSE);
                }
            }
        }
        // O canal fechado larga as mensagens: não se espera a pausa inteira por ele.
        tokio::select! {
            _ = sleep(pause) => {}
            _ = async { while waiting.recv().await.is_some() {} } => return,
        }
    }
}

async fn respond<I: Inbox>(attempt: Attempt<I>, mut waiting: UnboundedReceiver<(u8, Vec<u8>)>) {
    let mut offer = next(&mut waiting, UDP_OFFER).await;
    while let Some(data) = offer {
        let serve = async {
            match attempt.answer(&data).await {
                Ok(session) => attempt.join(session).await,
                Err(problem) => eprintln!("{}: sem UDP, continua por TCP: {problem:#}", attempt.tcp.medium.name),
            }
        };
        offer = tokio::select! {
            _ = serve => next(&mut waiting, UDP_OFFER).await,
            // Uma proposta nova quer dizer que o outro lado já largou a anterior. Sem o canal TCP
            // não vem mais nenhuma, e o de UDP continua.
            Some(offer) = next(&mut waiting, UDP_OFFER) => Some(offer),
        };
    }
}

/// `::ffff:192.168.1.4` é o mesmo que `192.168.1.4`.
pub fn plain(address: SocketAddr) -> SocketAddr {
    match address.ip().to_canonical() {
        ip @ IpAddr::V4(_) => SocketAddr::new(ip, address.port()),
        IpAddr::V6(_) => address,
    }
}
