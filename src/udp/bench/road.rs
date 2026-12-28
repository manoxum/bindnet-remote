//! O canal TCP da bancada: um só fluxo por ordem, com o CUBIC do Linux, a perda descoberta pelas
//! confirmações seguintes e 16 KiB por sair (`TCP_NOTSENT_LOWAT`). É o melhor TCP possível: o do
//! sistema espera ainda pelo menos 200 ms quando se perde o último pacote.
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bindnet_p2p::quic::keys::{GESTURES, Own};
use quinn::congestion::{BbrConfig, CubicConfig};
use quinn::{ClientConfig, Connection, Endpoint, EndpointConfig, ServerConfig, TokioRuntime, TransportConfig};
use tokio::time::sleep;

use super::air::{Air, Plug, address, plugs};
use crate::link::{Link, Medium, Set};
use crate::udp::session::meet;
use crate::wire::conn::{self, NETWORK, Raw, Secret};
use bindnet_p2p::near::run;

const UNSENT: u64 = 16 << 10;

pub type Heard = Arc<dyn Fn(u8, Vec<u8>) + Send + Sync>;

/// Os dois lados: canais e quem ouve em cada um.
pub struct Ends {
    pub near: (Arc<Set>, Heard),
    pub far: (Arc<Set>, Heard),
    /// Canais que caíram.
    pub fallen: AtomicUsize,
}

fn endpoint(plug: Arc<Plug>, server: Option<ServerConfig>) -> Endpoint {
    Endpoint::new_with_abstract_socket(EndpointConfig::default(), server, plug, Arc::new(TokioRuntime)).unwrap()
}

fn follow(connection: Connection) {
    tokio::spawn(async move {
        while connection.close_reason().is_none() {
            connection.set_send_window(connection.stats().path.cwnd + UNSENT);
            sleep(Duration::from_millis(1)).await;
        }
    });
}

pub async fn stream(there: &Arc<Air>, back: &Arc<Air>, bbr: bool) -> (Raw, Raw) {
    let (a, b) = plugs(there, back);
    let (one, two) = (Own::new().unwrap(), Own::new().unwrap());
    let mut transport = TransportConfig::default();
    transport.send_window(64 << 10);
    match bbr {
        true => transport.congestion_controller_factory(Arc::new(BbrConfig::default())),
        false => transport.congestion_controller_factory(Arc::new(CubicConfig::default())),
    };
    let transport = Arc::new(transport);
    let mut server = ServerConfig::with_crypto(Arc::new(two.server(one.fingerprint(), GESTURES).unwrap()));
    server.transport_config(transport.clone());
    let mut client = ClientConfig::new(Arc::new(one.client(two.fingerprint(), GESTURES).unwrap()));
    client.transport_config(transport);
    let (a, b) = (endpoint(a, None), endpoint(b, Some(server)));
    let dial = async {
        let connection = a.connect_with(client, address(2), "bindnet").unwrap().await.unwrap();
        let (mut send, receive) = connection.open_bi().await.unwrap();
        // O outro lado só vê o fluxo com o primeiro byte.
        send.write_all(&[0]).await.unwrap();
        (connection, tokio::io::join(receive, send))
    };
    let answer = async {
        let connection = b.accept().await.unwrap().await.unwrap();
        let (send, mut receive) = connection.accept_bi().await.unwrap();
        receive.read_exact(&mut [0]).await.unwrap();
        (connection, tokio::io::join(receive, send))
    };
    let ((ca, a), (cb, b)) = tokio::join!(dial, answer);
    follow(ca);
    follow(cb);
    (Box::new(a), Box::new(b))
}

/// Abre o canal TCP (`bbr`: com esse controle de débito em vez do CUBIC) e, com `udp`, o de UDP
/// ao lado, na mesma rede. Um canal que cai volta a abrir-se, como no programa.
pub fn build(there: Arc<Air>, back: Arc<Air>, ends: Arc<Ends>, udp: bool, bbr: bool) -> [AbortOnDrop; 2] {
    let (up, down, both) = (there.clone(), back.clone(), ends.clone());
    let tcp = tokio::spawn(async move {
        loop {
            slow(&up, &down, &both, bbr).await;
            sleep(Duration::from_secs(3)).await;
        }
    });
    let udp = tokio::spawn(async move {
        if !udp {
            return;
        }
        loop {
            fast(&there, &back, &ends).await;
            sleep(Duration::from_secs(3)).await;
        }
    });
    [tcp, udp].map(|task| AbortOnDrop(task.abort_handle()))
}

pub struct AbortOnDrop(pub tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn link(dialed: bool) -> Arc<Link> {
    Link::new(Medium { kind: "network", name: "Wi-Fi".into() }, "w".into(), "w".into(), dialed)
}

async fn slow(there: &Arc<Air>, back: &Arc<Air>, ends: &Ends, bbr: bool) {
    let (near, far) = stream(there, back, bbr).await;
    let secret = |issuer| Secret { id: [1; 16], key: [2; 32], issuer };
    let mine = secret(true);
    let opened = tokio::join!(conn::dial(near, NETWORK, &mine), conn::accept(far, |_| Some(secret(false))));
    let (Ok((ar, aw)), Ok((br, bw, ..))) = opened else { return };
    let (a, b) = (link(true), link(false));
    ends.near.0.add(a.clone());
    ends.far.0.add(b.clone());
    tokio::select! {
        _ = a.run(ar, aw, |kind, data| ends.near.1(kind, data)) => {}
        _ = b.run(br, bw, |kind, data| ends.far.1(kind, data)) => {}
    }
    ends.fallen.fetch_add(1, Ordering::Relaxed);
    a.close();
    b.close();
}

async fn fast(there: &Arc<Air>, back: &Arc<Air>, ends: &Ends) {
    let ((pa, pb), one, two) = (plugs(there, back), Own::new().unwrap(), Own::new().unwrap());
    let (rtt, for_a, for_b) = (Duration::from_millis(50), two.fingerprint(), one.fingerprint());
    let met = tokio::join!(meet(pa, address(2), one, for_a, true, rtt), meet(pb, address(1), two, for_b, false, rtt));
    let (Ok(sa), Ok(sb)) = met else { return };
    let (a, b) = (Link::over_udp(&link(true)), Link::over_udp(&link(false)));
    ends.near.0.add(a.clone());
    ends.far.0.add(b.clone());
    tokio::select! {
        _ = run(&*a, sa, |kind, data| ends.near.1(kind, data)) => {}
        _ = run(&*b, sb, |kind, data| ends.far.1(kind, data)) => {}
    }
    ends.fallen.fetch_add(1, Ordering::Relaxed);
    a.close();
    b.close();
}
