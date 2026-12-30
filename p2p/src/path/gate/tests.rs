use std::net::{IpAddr, Ipv4Addr};

use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::*;

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

async fn port() -> (UdpSocket, SocketAddr) {
    let socket = UdpSocket::bind((HERE, 0)).await.unwrap();
    let address = socket.local_addr().unwrap();
    (socket, address)
}

/// Só passa o que vem do outro nó; depois do encontro, só de onde ele já provou estar.
#[tokio::test]
async fn nothing_from_anyone_else_reaches_the_library() {
    let (_near, near) = port().await;
    let (_far, far) = port().await;
    let (_stranger, stranger) = port().await;
    let (mine, theirs) = (Key::new([1; 32], [2; 32]).unwrap(), Key::new([2; 32], [1; 32]).unwrap());
    let gate = Gate::new(Sockets::open(&|_| true).unwrap(), mine, vec![near, far]);
    assert_eq!((gate.admit(near, b"quic"), gate.admit(stranger, b"quic")), (Some(near), None));
    gate.settle(near);
    let ask = theirs.ask(1);
    // Um pacote verdadeiro, guardado e repetido por outra pessoa, não lhe abre a porta.
    assert_eq!((gate.admit(stranger, &ask), gate.admit(stranger, b"quic")), (None, None));
    assert_eq!(gate.admit(far, b"quic"), None, "anunciado, mas ainda não provou");
    assert_eq!(gate.admit(far, &ask), None, "uma batida nunca segue para a biblioteca");
    assert_eq!(gate.admit(far, b"quic"), Some(near), "outro caminho, o mesmo nome");
}

/// Um lado que responde às batidas; `false` cala-o sem que ninguém o diga.
fn answering(socket: UdpSocket, key: Key) -> Arc<AtomicBool> {
    let alive = Arc::new(AtomicBool::new(true));
    let on = alive.clone();
    tokio::spawn(async move {
        let mut buffer = [0; 1500];
        loop {
            let (size, from) = socket.recv_from(&mut buffer).await.unwrap();
            if on.load(Ordering::Relaxed)
                && let Some(Knock::Ask(turn)) = key.read(&buffer[..size])
            {
                socket.send_to(&key.answer(turn), from).await.unwrap();
            }
        }
    });
    alive
}

/// O caminho em uso cala-se logo a seguir a uma volta: com dados por confirmar, muda-se em cerca de
/// um segundo, sem esperar pela volta seguinte.
#[tokio::test]
async fn a_dead_way_is_left_in_about_a_second() {
    let ((near, first), (far, second)) = (port().await, port().await);
    let theirs = || Key::new([2; 32], [1; 32]).unwrap();
    let gate = Gate::new(Sockets::open(&|_| true).unwrap(), Key::new([1; 32], [2; 32]).unwrap(), vec![first, second]);
    let (alive, _other) = (answering(near, theirs()), answering(far, theirs()));
    let reading = gate.clone();
    tokio::spawn(async move {
        let mut buffer = [0; 1500];
        loop {
            let (size, from) = std::future::poll_fn(|context| reading.sockets.poll_receive(context, &mut buffer)).await;
            reading.admit(from, &buffer[..size]);
        }
    });
    // Um socket acabado de abrir ainda não envia: pergunta-se até haver respostas.
    while !gate.ways.lock().unwrap().choice() {
        gate.knock();
        sleep(Duration::from_millis(5)).await;
    }
    gate.settle(first);
    sleep(Duration::from_millis(100)).await;
    alive.store(false, Ordering::Relaxed);
    let started = Instant::now();
    while gate.way(first) != second {
        gate.sent(first);
        assert!(started.elapsed() < Duration::from_millis(1800), "ficou no caminho morto");
        sleep(Duration::from_millis(20)).await;
    }
    assert!(started.elapsed() >= DOUBT, "mudou antes de haver razão");
}

/// Enquanto chegam confirmações, ou sem nada enviado, não há silêncio nenhum.
#[tokio::test(start_paused = true)]
async fn silence_counts_only_what_was_sent_and_not_answered() {
    let mut quiet = quiet::Quiet::default();
    tokio::time::advance(DOUBT * 20).await;
    assert!(!quiet.sent(None), "só agora se enviou");
    for _ in 0..100 {
        tokio::time::advance(DOUBT / 2).await;
        assert!(!quiet.sent(None));
        quiet.heard();
    }
    quiet.sent(None);
    tokio::time::advance(DOUBT).await;
    assert!(!quiet.lasts(Some(DOUBT)), "um caminho demorado não está calado");
    assert_eq!((quiet.sent(None), quiet.sent(None)), (true, false), "avisa-se uma vez");
}
