//! Um nó não enche a memória deste processo, que também faz o controle.
use super::super::segment::Segment;
use super::super::state::memory::{Everyone, Memory};
use super::super::{BUSY, CEILING, FLOOR, NARROW, TOTAL, WINDOW, relay};
use super::*;
use crate::link::{Link, Medium};
use crate::wire::frames::{TUNNEL_DATA, TUNNEL_RESET};
use tokio::net::TcpStream;

const PIECE: usize = 16 << 10;

fn link() -> Arc<Link> {
    Link::new(Medium { kind: "network", name: "rede".into() }, "a".into(), "b".into(), true)
}

fn feed(tunnel: &Arc<Tunnel>, link: &Arc<Link>, id: u32) {
    for offset in (0..WINDOW).step_by(PIECE) {
        tunnel.receive(link, TUNNEL_DATA, Segment { offset, flags: 0, data: vec![1; PIECE] }.encode(id, 0));
    }
}

#[tokio::test]
async fn connections_nobody_reads_do_not_pile_up() {
    let (tunnel, link) = (Tunnel::new(true, echo().await), link());
    let mut kept = vec![];
    for id in (2..2 + 2 * 64).step_by(2) {
        kept.push(tunnel.join(id));
        feed(&tunnel, &link, id);
        let state = tunnel.state.lock().unwrap();
        let load = state.load();
        assert!(load.held <= CEILING + PIECE as u64);
        assert!(if load.held > TOTAL { state.window() <= NARROW } else { state.window() * load.moving <= TOTAL }, "{} para {}", state.window(), load.moving);
    }
    let left = tunnel.state.lock().unwrap().flows.len() as u64;
    assert!((TOTAL / WINDOW..=CEILING / WINDOW + 1).contains(&left), "ficaram {left}");
}

/// O limite é um só, sejam quantos forem os nós.
#[tokio::test]
async fn another_node_shares_the_same_memory() {
    let (one, two, link, everyone) = (Tunnel::new(true, echo().await), Tunnel::new(true, echo().await), link(), Everyone::default());
    for tunnel in [&one, &two] {
        tunnel.state.lock().unwrap().memory = Memory::among(everyone.clone());
    }
    let mut kept = vec![];
    for id in (2..2 + 2 * (TOTAL / WINDOW + 1) as u32).step_by(2) {
        kept.push(one.join(id));
        feed(&one, &link, id);
    }
    assert_eq!(two.state.lock().unwrap().window(), NARROW);
    let ids: Vec<u32> = one.state.lock().unwrap().flows.keys().copied().collect();
    ids.into_iter().for_each(|id| one.state.lock().unwrap().cut(id));
    assert_eq!(two.state.lock().unwrap().window(), WINDOW);
}

/// Um nó que não lê enche a memória: quem perde ligações é ele, e não outro que usa pouco.
#[tokio::test]
async fn only_the_heaviest_node_is_cut() {
    let (heavy, light, link, everyone) = (Tunnel::new(true, echo().await), Tunnel::new(true, echo().await), link(), Everyone::default());
    let mut kept = vec![light.join(2)];
    light.state.lock().unwrap().memory = Memory::among(everyone.clone());
    // O pesado encheu-se quando ainda estava sozinho, até ao limite e não mais.
    for id in (2..2 + 2 * (CEILING / WINDOW) as u32).step_by(2) {
        kept.push(heavy.join(id));
        feed(&heavy, &link, id);
    }
    heavy.state.lock().unwrap().memory = Memory::among(everyone.clone());
    // Um só cadeado de cada vez: os dois na mesma expressão prendiam o ensaio.
    let held = heavy.state.lock().unwrap().load().held;
    let before = (held, heavy.state.lock().unwrap().flows.len());
    assert_eq!(before, (CEILING, (CEILING / WINDOW) as usize));
    for offset in (0..4 * PIECE as u64).step_by(PIECE) {
        light.receive(&link, TUNNEL_DATA, Segment { offset, flags: 0, data: vec![1; PIECE] }.encode(2, 0));
    }
    assert!(light.state.lock().unwrap().flows.contains_key(&2), "cortou-se quem quase nada guardava");
    assert!(heavy.state.lock().unwrap().relieve().is_some(), "o que mais guarda não largou nada");
    assert!(light.state.lock().unwrap().load().held <= CEILING);
}

/// Com várias ligações a receber, as janelas somadas cabem no total; as que só estão abertas não
/// contam.
#[tokio::test(start_paused = true)]
async fn windows_shrink_with_the_connections_in_use() {
    let (tunnel, link) = (Tunnel::new(true, relay::Target::from(SocketAddr::from(([127, 0, 0, 1], 9)))), link());
    let mut kept: Vec<_> = (2..42).step_by(2).map(|id| tunnel.join(id)).collect();
    assert_eq!(tunnel.state.lock().unwrap().window(), WINDOW, "paradas não tiram nada às outras");
    for (busy, id) in (2..18).step_by(2).enumerate() {
        tunnel.receive(&link, TUNNEL_DATA, Segment { offset: 0, flags: 0, data: vec![1; PIECE] }.encode(id, 0));
        assert_eq!(kept[busy].try_recv().map(|data| data.len()), Ok(PIECE));
        tunnel.consumed(id, PIECE);
        assert_eq!(tunnel.state.lock().unwrap().window(), WINDOW.min(TOTAL / (busy as u64 + 1)));
    }
    tokio::time::advance(BUSY).await;
    assert_eq!(tunnel.state.lock().unwrap().window(), WINDOW);
}

#[tokio::test]
async fn many_senders_share_the_room_and_none_stops() {
    let tunnel = Tunnel::new(true, echo().await);
    let mut open = vec![];
    for _ in 0..40 {
        let (id, arriving) = tunnel.open();
        while timeout(Duration::from_millis(20), tunnel.write(id, vec![0; PIECE])).await == Ok(true) {}
        open.push((id, arriving));
    }
    let state = tunnel.state.lock().unwrap();
    let buffered: Vec<u64> = state.flows.values().map(|flow| flow.out.buffered()).collect();
    assert!(buffered.iter().sum::<u64>() <= TOTAL + 40 * (FLOOR + PIECE as u64), "{buffered:?}");
    assert!(buffered.iter().all(|size| *size >= FLOOR), "{buffered:?}");
}

/// Cortada, larga logo a aplicação que não lia, com o que guardava para ela.
#[tokio::test]
async fn a_cut_connection_lets_go_of_its_application() {
    let (tunnel, link, listener) = (Tunnel::new(true, echo().await), link(), TcpListener::bind("127.0.0.1:0").await.unwrap());
    let (application, accepted) = tokio::join!(TcpStream::connect(listener.local_addr().unwrap()), listener.accept());
    let (_application, arriving) = (application.unwrap(), tunnel.join(2));
    let work = tokio::spawn(relay::carry(tunnel.clone(), 2, accepted.unwrap().0, arriving));
    sleep(Duration::from_millis(50)).await;
    feed(&tunnel, &link, 2);
    tunnel.receive(&link, TUNNEL_RESET, 2u32.to_be_bytes().to_vec());
    timeout(Duration::from_secs(2), work).await.expect("ficou presa").unwrap();
}
