//! Dois routers de casa, de mentira: cada porta pública é um socket neste computador, e entre elas
//! aplicam-se as regras de cada tipo de NAT (RFC 4787).
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use super::*;

/// Que porta pública usa quem sai, e quem pode entrar por ela.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Nat {
    /// Uma só porta; entra qualquer porta de um endereço com quem já se falou.
    Address,
    /// Uma só porta; entra só o endereço e a porta com quem já se falou.
    Port,
    /// Uma porta por destino, e entra só esse destino.
    Symmetric,
}

struct Side {
    nat: Nat,
    /// O socket verdadeiro, atrás do router.
    inside: SocketAddr,
    public: Arc<UdpSocket>,
    /// Portas públicas abertas para um só destino.
    others: HashMap<SocketAddr, Arc<UdpSocket>>,
    /// (porta pública, destino) por onde já se saiu.
    left: HashSet<(SocketAddr, SocketAddr)>,
}

struct Internet(Mutex<[Side; 2]>);

async fn port() -> Arc<UdpSocket> {
    Arc::new(UdpSocket::bind((HERE, 0)).await.unwrap())
}

impl Internet {
    /// Leva o que chega à porta pública `door`, do lado `owner`.
    fn serve(self: Arc<Self>, owner: usize, door: Arc<UdpSocket>) {
        tokio::spawn(async move {
            let (mut buffer, here) = ([0; 1500], door.local_addr().unwrap());
            while let Ok((size, from)) = door.recv_from(&mut buffer).await {
                let sender = 1 - owner;
                let spare = port().await;
                let (out, inside) = {
                    let mut sides = self.0.lock().unwrap();
                    if sides[sender].inside != from {
                        continue;
                    }
                    let side = &mut sides[sender];
                    let out = match side.nat {
                        Nat::Symmetric => side.others.entry(here).or_insert_with(|| {
                            self.clone().serve(sender, spare.clone());
                            spare
                        }),
                        _ => &side.public,
                    };
                    let out = out.clone();
                    let source = out.local_addr().unwrap();
                    side.left.insert((source, here));
                    let side = &sides[owner];
                    let known = |(mine, theirs): &(SocketAddr, SocketAddr)| {
                        *mine == here && (*theirs == source || side.nat == Nat::Address && sides[sender].owns(theirs))
                    };
                    if !side.left.iter().any(known) {
                        continue;
                    }
                    (out, side.inside)
                };
                let _ = out.send_to(&buffer[..size], inside).await;
            }
        });
    }
}

impl Side {
    /// Todas as portas de um router têm o mesmo endereço; aqui só se distinguem por serem dele.
    fn owns(&self, address: &SocketAddr) -> bool {
        self.public.local_addr().unwrap() == *address || self.others.values().any(|port| port.local_addr().unwrap() == *address)
    }
}

async fn between(a: Nat, b: Nat) -> (Option<Reason>, Option<Reason>, Duration) {
    let ((mut one, mut for_b), (mut two, mut for_a)) = (side().await, side().await);
    let (public_a, public_b) = (port().await, port().await);
    let new = |nat, routes: &Routes, public: &Arc<UdpSocket>| Side {
        nat,
        inside: routes.addresses[0],
        public: public.clone(),
        others: HashMap::new(),
        left: HashSet::new(),
    };
    let internet = Arc::new(Internet(Mutex::new([new(a, &for_b, &public_a), new(b, &for_a, &public_b)])));
    // O que cada um sabe do outro é o que o servidor STUN viu.
    (for_b.addresses, for_a.addresses) = (vec![public_a.local_addr().unwrap()], vec![public_b.local_addr().unwrap()]);
    internet.clone().serve(0, public_a);
    internet.serve(1, public_b);
    for meeting in [&mut one, &mut two] {
        (meeting.asked, meeting.found.seen) = (true, true);
    }
    let start = Instant::now();
    let (one, two) = tokio::join!(one.join(&for_a, true), two.join(&for_b, false));
    (one.err(), two.err(), start.elapsed())
}

#[tokio::test]
async fn ordinary_routers_are_crossed_and_the_hard_ones_say_why() {
    use Nat::*;
    let open = [(Port, Port), (Address, Port), (Address, Address), (Symmetric, Address), (Address, Symmetric)];
    let shut = [(Symmetric, Symmetric), (Symmetric, Port), (Port, Symmetric)];
    let crossing = open.map(|(a, b)| tokio::spawn(async move { (a, b, between(a, b).await) }));
    let blocked = shut.map(|(a, b)| tokio::spawn(async move { (a, b, between(a, b).await) }));
    for work in crossing {
        let (a, b, (one, two, took)) = work.await.unwrap();
        println!("{a:?} com {b:?}: {} ms", took.as_millis());
        assert_eq!((one, two), (None, None), "{a:?} {b:?}");
    }
    for work in blocked {
        let (a, b, (one, two, took)) = work.await.unwrap();
        println!("{a:?} com {b:?}: não passa, {} ms", took.as_millis());
        assert_eq!((one, two), (Some(Reason::Nat), Some(Reason::Nat)), "{a:?} {b:?}");
        assert!(took < Duration::from_secs(10));
    }
}
