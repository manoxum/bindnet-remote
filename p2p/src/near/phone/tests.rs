use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Instant;

use super::*;
use crate::near::{AUDIO, VIDEO};

const KEY: u8 = 15;
const TEXT: u8 = 16;

/// No Windows um socket IPv6 só aceita IPv4 se isso lhe for pedido, como o Java faz.
fn both_families() -> UdpSocket {
    let socket = socket2::Socket::new(socket2::Domain::IPV6, socket2::Type::DGRAM, None).unwrap();
    socket.set_only_v6(false).unwrap();
    socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)).into()).unwrap();
    socket.into()
}

/// O app e um computador que atende, cada um no seu fio. `v6`: o socket do app é das duas famílias, como o do Java.
fn pair(v6: bool) -> (Arc<Phone>, Arc<Phone>) {
    let here = |v6: bool| if v6 { both_families() } else { UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap() };
    let phone = Arc::new(Phone::open(here(v6), Duration::from_secs(3)).unwrap());
    let computer = Arc::new(Phone::open(here(false), Duration::from_secs(3)).unwrap());
    let (offer, answer) = (phone.offer().to_vec(), computer.offer().to_vec());
    let (port, theirs) = Offer::read(&offer).unwrap();
    let (socket, own) = computer.start.lock().unwrap().take().unwrap();
    let lanes = computer.lanes.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let remote = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let wire = Wire::new(tokio::net::UdpSocket::from_std(socket).unwrap(), remote).await.unwrap();
            if let Ok(session) = meet(wire, remote, own, theirs, false, Duration::from_millis(10)).await {
                run(&*lanes, session, |_, _| ()).await;
            }
            lanes.ended();
        });
    });
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let handle = runtime.handle().clone();
    std::thread::spawn(move || runtime.block_on(std::future::pending::<()>()));
    let _guard = handle.enter();
    assert!(phone.connect(&answer, (Ipv4Addr::LOCALHOST, 1).into(), Duration::from_millis(10)));
    (phone, computer)
}

#[test]
fn frames_cross_both_ways_and_a_picture_holds_nothing() {
    for v6 in [false, true] {
        let (phone, computer) = pair(v6);
        assert!(phone.send((KEY, vec![1, 2, 3]), false));
        assert_eq!(computer.receive(), Some((KEY, vec![1, 2, 3])));
        // Um texto que não cabe num pacote chega inteiro e antes do que vem atrás.
        let text = vec![7; 9000];
        assert!(computer.send((TEXT, text.clone()), false) && computer.send((KEY, vec![4]), false));
        assert_eq!((phone.receive(), phone.receive()), (Some((TEXT, text)), Some((KEY, vec![4]))));
        let picture = [vec![1], vec![9; 1 << 20]].concat();
        assert!(computer.send((VIDEO, picture.clone()), true) && computer.send((AUDIO, vec![5; 80]), false));
        let mut got = vec![phone.receive().unwrap(), phone.receive().unwrap()];
        got.sort();
        assert!(got == [(VIDEO, picture), (AUDIO, vec![5; 80])]);
    }
}

#[test]
fn closing_wakes_both_sides() {
    let (phone, computer) = pair(false);
    let waiting = std::thread::spawn({
        let phone = phone.clone();
        move || phone.receive()
    });
    std::thread::sleep(Duration::from_millis(50));
    let start = Instant::now();
    phone.close();
    assert_eq!((waiting.join().unwrap(), computer.receive()), (None, None));
    assert!(start.elapsed() < Duration::from_secs(1) && !phone.send((KEY, vec![]), false));
}

#[test]
fn a_bad_answer_or_silence_is_refused() {
    let open = || Phone::open(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap(), Duration::from_secs(1)).unwrap();
    assert!(!open().connect(b"{}", (Ipv4Addr::LOCALHOST, 1).into(), Duration::ZERO));
}

/// Com o ecrã parado não passa nenhuma imagem: o canal não pode acabar por isso.
#[test]
fn a_still_screen_does_not_end_the_link() {
    let (phone, computer) = pair(false);
    for _ in 0..13 {
        std::thread::sleep(Duration::from_millis(500));
        assert!(phone.send((KEY, vec![1]), false), "o canal acabou");
        assert!(computer.receive().is_some());
    }
}
