//! O que a internet direta garante, um ensaio por garantia. Cada nome vai na bateria.
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use quinn::{Connection, Endpoint};
use tokio::net::UdpSocket;
use tokio::time::{sleep, timeout};

use super::keys::{Fingerprint, GESTURES, Own, PICTURES};
use super::transport::{client, server};

const RTT: Duration = Duration::from_millis(10);
const SOON: Duration = Duration::from_secs(2);

fn here() -> SocketAddr {
    (Ipv4Addr::LOCALHOST, 0).into()
}

fn attending(own: &Own, theirs: Fingerprint, name: &[u8]) -> (Endpoint, SocketAddr) {
    let endpoint = Endpoint::server(server(own, theirs, name, RTT).unwrap(), here()).unwrap();
    let address = endpoint.local_addr().unwrap();
    (endpoint, address)
}

async fn dial(from: &Endpoint, own: &Own, theirs: Fingerprint, name: &[u8], to: SocketAddr) -> Option<Connection> {
    let connecting = from.connect_with(client(own, theirs, name, RTT).unwrap(), to, "bindnet").unwrap();
    timeout(SOON, connecting).await.ok()?.ok()
}

/// Quem atende só fica com a ligação de quem prova a chave combinada, e quem liga também.
async fn meets(server_expects: Fingerprint, client_expects: Fingerprint, a: &Own, b: &Own, names: (&[u8], &[u8])) -> bool {
    let (door, address) = attending(a, server_expects, names.0);
    let from = Endpoint::client(here()).unwrap();
    let attend = async { timeout(SOON, async { door.accept().await?.await.ok() }).await.ok().flatten() };
    let (inside, outside) = tokio::join!(attend, dial(&from, b, client_expects, names.1, address));
    inside.is_some() && outside.is_some()
}

#[tokio::test]
async fn both_sides_prove_who_they_are() {
    let (a, b, other) = (Own::new().unwrap(), Own::new().unwrap(), Own::new().unwrap());
    let same = (GESTURES, GESTURES);
    assert!(meets(b.fingerprint(), a.fingerprint(), &a, &b, same).await);
    assert!(!meets(other.fingerprint(), a.fingerprint(), &a, &b, same).await, "entrou quem não era esperado");
    assert!(!meets(b.fingerprint(), other.fingerprint(), &a, &b, same).await, "ligou a quem não era esperado");
}

/// Uma ligação feita para os gestos não passa pela da imagem, nem por uma versão futura mais fraca.
#[tokio::test]
async fn a_connection_never_passes_for_another_kind() {
    let (a, b) = (Own::new().unwrap(), Own::new().unwrap());
    assert!(!meets(b.fingerprint(), a.fingerprint(), &a, &b, (GESTURES, PICTURES)).await);
    assert!(!meets(b.fingerprint(), a.fingerprint(), &a, &b, (GESTURES, &b"bindnet-gestures/0"[..])).await);
}

/// Cada ligação tem chaves só suas, mesmo entre as mesmas duas identidades, e nada segue antes do
/// aperto de mão: quem guardar o tráfego e roubar depois uma chave não lê o que já passou.
#[tokio::test]
async fn every_connection_has_its_own_keys_and_nothing_goes_early() {
    let (a, b) = (Own::new().unwrap(), Own::new().unwrap());
    let (door, address) = attending(&a, b.fingerprint(), GESTURES);
    let from = Endpoint::client(here()).unwrap();
    let mut seen = vec![];
    for _ in 0..3 {
        let config = client(&b, a.fingerprint(), GESTURES, RTT).unwrap();
        let Err(connecting) = from.connect_with(config, address, "bindnet").unwrap().into_0rtt() else { panic!("aceitou enviar antes do aperto de mão") };
        let (inside, outside) = tokio::join!(async { door.accept().await.unwrap().await.unwrap() }, connecting);
        let (mut near, mut far) = ([0; 32], [0; 32]);
        outside.unwrap().export_keying_material(&mut near, b"ensaio", b"").unwrap();
        inside.export_keying_material(&mut far, b"ensaio", b"").unwrap();
        assert!(near == far && !seen.contains(&near), "chaves repetidas");
        seen.push(near);
    }
}

/// Um router no caminho, que guarda o que passa de quem liga para quem atende.
struct Tap {
    address: SocketAddr,
    socket: Arc<UdpSocket>,
    kept: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Tap {
    async fn new(door: SocketAddr) -> Tap {
        let (front, socket) = (UdpSocket::bind(here()).await.unwrap(), Arc::new(UdpSocket::bind(here()).await.unwrap()));
        let (address, kept, back) = (front.local_addr().unwrap(), Arc::new(Mutex::new(vec![])), socket.clone());
        let keeping = kept.clone();
        tokio::spawn(async move {
            let (mut caller, mut up, mut down) = (address, [0; 2048], [0; 2048]);
            loop {
                tokio::select! {
                    Ok((size, from)) = front.recv_from(&mut up) => {
                        caller = from;
                        keeping.lock().unwrap().push(up[..size].to_vec());
                        let _ = back.send_to(&up[..size], door).await;
                    }
                    Ok((size, _)) = back.recv_from(&mut down) => { let _ = front.send_to(&down[..size], caller).await; }
                }
            }
        });
        Tap { address, socket, kept }
    }

    async fn repeat(&self, door: SocketAddr) {
        let kept = self.kept.lock().unwrap().clone();
        for packet in kept {
            let _ = self.socket.send_to(&packet, door).await;
        }
    }
}

/// O que se gravou não faz nada: nem na mesma ligação, nem numa porta aberta depois.
#[tokio::test]
async fn what_was_recorded_is_worth_nothing() {
    let (a, b) = (Own::new().unwrap(), Own::new().unwrap());
    let (door, address) = attending(&a, b.fingerprint(), GESTURES);
    let tap = Tap::new(address).await;
    let from = Endpoint::client(here()).unwrap();
    let (inside, outside) = tokio::join!(async { door.accept().await.unwrap().await.unwrap() }, dial(&from, &b, a.fingerprint(), GESTURES, tap.address));
    outside.as_ref().unwrap().send_datagram(b"clique".to_vec().into()).unwrap();
    assert_eq!(inside.read_datagram().await.unwrap()[..], *b"clique");
    tap.repeat(address).await;
    assert!(timeout(Duration::from_millis(300), inside.read_datagram()).await.is_err(), "o mesmo clique contou duas vezes");
    let (later, address) = attending(&a, b.fingerprint(), GESTURES);
    let entered = async { timeout(SOON, async { later.accept().await?.await.ok() }).await.ok().flatten() };
    let (entered, ()) = tokio::join!(entered, async {
        sleep(Duration::from_millis(50)).await;
        tap.repeat(address).await;
    });
    assert!(entered.is_none(), "uma ligação gravada voltou a abrir");
}
