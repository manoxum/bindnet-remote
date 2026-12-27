use tokio::io::duplex;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::sleep;

use super::*;
use crate::link::Medium;
use crate::wire::cards::{CAMERA, DEVICE_ACK, DEVICE_INFO, DEVICE_STOP};
use crate::wire::conn::{self, NETWORK, Reader, Writer};
use crate::wire::frames::{HELD, PING, RESUME};

const KEY: &str = "0909090909090909090909090909090909090909090909090909090909090909";
const INFO: &[u8] = br#"{"width":1280,"height":720,"fps":30,"facing":"back"}"#;

fn phone(change: impl FnOnce(&mut CardNode)) -> Vec<TunnelNode> {
    let mut card =
        CardNode { device: "camera".into(), id: "0a".repeat(16), key: KEY.into(), media: vec!["network".into(), "usb".into()], ..CardNode::default() };
    change(&mut card);
    vec![TunnelNode { node: "n1".into(), name: "celular".into(), cards: vec![card], ..TunnelNode::default() }]
}

fn deck() -> (Deck, UnboundedSender<Event>) {
    let (events, _) = unbounded_channel();
    let mut deck = Deck { looked: Some(Instant::now()), ..Deck::default() };
    deck.keep(&mut phone(|_| ()), &events);
    (deck, events)
}

#[test]
fn nothing_far_is_ever_accepted() {
    for names in [vec![], vec!["p2p".to_string(), "gateway".into(), "bluetooth".into()]] {
        assert!(["p2p", "gateway", "bluetooth", "network", "usb"].iter().all(|kind| !near(&names).has(kind)), "{names:?}");
    }
    assert!(near(&["usb".into(), "p2p".into()]).has("usb"));
}

/// O lado do celular de uma ligação por `kind`.
async fn join(deck: &mut Deck, kind: &'static str) -> (Reader, Writer) {
    let secret = phone(|_| ())[0].cards[0].secret(true).unwrap();
    let theirs = Secret { issuer: false, ..secret.clone() };
    let (near, far) = duplex(64 << 10);
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &secret), conn::accept(Box::new(far), |_| Some(theirs.clone())));
    let (reader, writer, ..) = accepted.unwrap();
    let new = Connected {
        node: secret.id,
        reader,
        writer,
        medium: Medium { kind, name: kind.into() },
        path: "p".into(),
        remote: "r".into(),
        dialed: false,
        ends: None,
        flows: None,
    };
    assert!(deck.join(new, &Greeting::default()).is_none(), "o canal é deste aparelho");
    dialed.unwrap()
}

async fn next(reader: &mut Reader) -> (u8, Vec<u8>) {
    loop {
        let (kind, data) = reader.read().await.unwrap();
        // A apresentação, a medida e o reinício do teclado, que qualquer canal novo traz.
        if ![PING, HELLO, RESUME, HELD].contains(&kind) {
            return (kind, data);
        }
    }
}

fn image(key: bool, seq: u32) -> Vec<u8> {
    [&[key as u8][..], &seq.to_be_bytes(), &[0; 8], b"au"].concat()
}

#[tokio::test(start_paused = true)]
async fn waits_for_a_whole_image_and_stops_from_here() {
    let (mut deck, events) = deck();
    let (mut reader, mut writer) = join(&mut deck, "network").await;
    // Sem dizer o que é, nada se aproveita.
    writer.write(CAMERA, &image(false, 1)).await.unwrap();
    writer.write(DEVICE_INFO, b"{\"width\":9}").await.unwrap();
    writer.write(DEVICE_INFO, INFO).await.unwrap();
    writer.write(CAMERA, &[1, 2, 3]).await.unwrap();
    writer.write(CAMERA, &image(false, 7)).await.unwrap();
    assert_eq!(next(&mut reader).await, (DEVICE_ACK, vec![0, 0, 0, 7, 1]), "pede uma imagem-chave");
    let shown = deck.describe()["n1"]["camera"].clone();
    assert_eq!((shown.state, shown.info.width, shown.links.len()), ("off", 1280, 1), "sem imagem não há dispositivo");

    deck.keep(&mut phone(|card| card.wish = serde_json::json!({"turn": 1, "quality": "1080p"})), &events);
    let (kind, wish) = next(&mut reader).await;
    assert_eq!((kind, serde_json::from_slice::<serde_json::Value>(&wish).unwrap()["quality"].as_str()), (DEVICE_SET, Some("1080p")));

    deck.keep(&mut phone(|card| card.stop = 1), &events);
    assert_eq!(next(&mut reader).await, (DEVICE_STOP, vec![]));
    assert_eq!(deck.describe()["n1"]["camera"].info.width, 0);
}

#[tokio::test(start_paused = true)]
async fn silence_ends_the_use() {
    let (mut deck, _events) = deck();
    let (mut reader, mut writer) = join(&mut deck, "usb").await;
    writer.write(DEVICE_INFO, INFO).await.unwrap();
    assert_eq!(next(&mut reader).await.0, DEVICE_STOP);
    assert!(deck.describe()["n1"]["camera"].problem.contains("caiu"));
}

#[tokio::test]
async fn the_term_ends_without_the_server() {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let (mut deck, events) = deck();
    deck.keep(&mut phone(|card| card.expires_at = now), &events);
    assert!(deck.describe().is_empty(), "um prazo passado não abre nada");
    deck.keep(&mut phone(|card| card.expires_at = now + 2), &events);
    let (mut reader, mut writer) = join(&mut deck, "network").await;
    writer.write(DEVICE_INFO, INFO).await.unwrap();
    let (kind, why) = next(&mut reader).await;
    assert_eq!((kind, String::from_utf8(why).unwrap().contains("prazo")), (DEVICE_STOP, true));
    while reader.read().await.is_ok() {}
}

#[tokio::test(start_paused = true)]
async fn revoking_closes_the_link_and_the_medium_is_checked() {
    let (mut deck, events) = deck();
    let (mut reader, _writer) = join(&mut deck, "network").await;
    deck.keep(&mut phone(|card| card.key = "08".repeat(32)), &events);
    while reader.read().await.is_ok() {}
    deck.keep(&mut phone(|_| ()), &events);
    let (mut reader, _writer) = join(&mut deck, "gateway").await;
    sleep(Duration::from_millis(10)).await;
    assert!(reader.read().await.is_err(), "a imagem nunca passa pela internet");
    deck.keep(&mut [], &events);
    assert!(deck.describe().is_empty());
}
