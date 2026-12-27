//! Um nó não enche a memória deste processo, que também faz o controle.
use super::super::segment::Segment;
use super::super::state::memory::{Everyone, Memory};
use super::super::{CEILING, FLOOR, NARROW, TOTAL, WINDOW, relay};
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
        assert!(state.holding() <= CEILING + PIECE as u64);
        assert_eq!(state.window(), if state.holding() > TOTAL { NARROW } else { WINDOW });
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
