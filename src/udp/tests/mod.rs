use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

use super::{Inbox, Upgrade};
use crate::link::{Frame, Link, Medium, Session, Set};
use crate::wire::conn::{self, NETWORK, Secret};
use crate::wire::frames::{AUDIO, CLIPBOARD, HELD, HELLO, KEY, RESUME, SPEAKER, TEXT, UDP_ANSWER, UDP_OFFER, VIDEO};

mod refusals;

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

#[derive(Default)]
pub struct Heard(pub Mutex<Vec<(bool, Frame)>>);

impl Inbox for Heard {
    fn receive(&self, from: &Arc<Link>, kind: u8, data: Vec<u8>) {
        self.0.lock().unwrap().push((from.udp, (kind, data)));
    }

    fn closed(&self) {}
}

impl Heard {
    fn take(&self) -> Vec<(bool, Frame)> {
        self.0.lock().unwrap().drain(..).filter(|(_, (kind, _))| ![HELLO, UDP_OFFER, UDP_ANSWER, RESUME, HELD].contains(kind)).collect()
    }
}

/// Um lado, com o canal TCP verdadeiro e o que o hub faz com ele. `says`: anuncia o UDP;
/// `knows`: responde.
pub fn side<I: Inbox>(stream: TcpStream, dialed: bool, says: bool, knows: bool, heard: Arc<I>) -> (Arc<Set>, Arc<I>, Arc<Link>) {
    let links = Set::new(dialed);
    let tcp = Link::new(Medium { kind: "network", name: "ensaio".into() }, "ensaio".into(), "ensaio".into(), dialed);
    links.add(tcp.clone());
    stream.set_nodelay(true).unwrap();
    let ends = (stream.local_addr().unwrap(), stream.peer_addr().unwrap());
    let upgrade = knows.then(|| Upgrade::start(tcp.clone(), ends, links.clone(), heard.clone()));
    tcp.send(HELLO, if says { br#"{"udp":true}"#.to_vec() } else { b"{}".to_vec() });
    let (link, inbox) = (tcp.clone(), heard.clone());
    tokio::spawn(async move {
        let secret = Secret { id: [1; 16], key: [2; 32], issuer: dialed };
        let (reader, writer) = match dialed {
            true => conn::dial(Box::new(stream), NETWORK, &secret).await.unwrap(),
            false => conn::accept(Box::new(stream), |_| Some(secret.clone())).await.map(|(reader, writer, ..)| (reader, writer)).unwrap(),
        };
        let receive = |kind, data: Vec<u8>| {
            if let Some(upgrade) = &upgrade {
                upgrade.receive(kind, &data);
            }
            inbox.receive(&link, kind, data);
        };
        link.run(reader, writer, receive).await;
    });
    (links, heard, tcp)
}

pub async fn pair(knows: bool) -> [(Arc<Set>, Arc<Heard>, Arc<Link>); 2] {
    sides(knows, knows).await
}

async fn sides(says: bool, knows: bool) -> [(Arc<Set>, Arc<Heard>, Arc<Link>); 2] {
    let listener = TcpListener::bind((HERE, 0)).await.unwrap();
    let (a, b) = tokio::join!(TcpStream::connect(listener.local_addr().unwrap()), listener.accept());
    [side(a.unwrap(), true, true, true, Arc::default()), side(b.unwrap().0, false, says, knows, Arc::default())]
}

pub async fn until(what: impl Fn() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !what() {
            sleep(Duration::from_millis(5)).await
        }
    })
    .await
    .expect("não aconteceu a tempo");
}

fn over_udp(links: &Set) -> bool {
    links.of(Session::Control).is_some_and(|link| link.udp)
}

#[tokio::test]
async fn everything_moves_to_udp_and_keeps_its_order() {
    let [(a, _, tcp), (b, heard, _)] = pair(true).await;
    until(|| over_udp(&a) && over_udp(&b)).await;
    let long = vec![b'x'; 200_000];
    a.send(KEY, vec![0, 30, 1]);
    a.send(CLIPBOARD, long.clone());
    a.send(TEXT, b"ola".to_vec());
    a.send(KEY, vec![0, 30, 0]);
    let link = a.of(Session::Control).unwrap();
    let picture = |key: u8, size| [vec![key], vec![9; size]].concat();
    assert!(link.send_media(VIDEO, picture(1, 300_000), 1 << 20) && link.send_media(VIDEO, picture(0, 50_000), 1 << 20));
    assert!(link.send_media(AUDIO, vec![5; 90], 1 << 20) && link.send_media(SPEAKER, vec![6; 90], 1 << 20));
    let mut all = vec![];
    timeout(Duration::from_secs(5), async {
        while all.len() < 8 {
            all.extend(heard.take());
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("faltou alguma coisa");
    assert!(all.iter().all(|(udp, _)| *udp));
    let of = |wanted: &[u8]| all.iter().map(|(_, frame)| frame).filter(|(kind, _)| wanted.contains(kind)).cloned().collect::<Vec<_>>();
    assert_eq!(of(&[KEY, CLIPBOARD, TEXT]), [(KEY, vec![0, 30, 1]), (CLIPBOARD, long), (TEXT, b"ola".to_vec()), (KEY, vec![0, 30, 0])]);
    assert_eq!(of(&[VIDEO]), [(VIDEO, picture(1, 300_000)), (VIDEO, picture(0, 50_000))]);
    assert_eq!(of(&[AUDIO, SPEAKER]), [(AUDIO, vec![5; 90]), (SPEAKER, vec![6; 90])]);
    // O TCP pode cair; revogar fecha também o de UDP.
    tcp.close();
    sleep(Duration::from_millis(50)).await;
    assert!(over_udp(&a));
    a.close();
    until(|| b.links().is_empty()).await;
}
