use tokio::io::AsyncReadExt;
use tokio::net::TcpSocket;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep};

use super::*;
use crate::wire::conn::{NETWORK, USB};

fn secret(issuer: bool) -> Secret {
    Secret { id: [7; 16], key: [1; 32], issuer }
}

/// Por 127.0.0.x só entra quem vem pelo cabo: os ensaios usam essa porta.
async fn serving() -> (SocketAddr, mpsc::UnboundedReceiver<Connected>) {
    serving_at(Entry::Cable).await
}

async fn serving_at(entry: Entry) -> (SocketAddr, mpsc::UnboundedReceiver<Connected>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (address, (linked, links)) = (listener.local_addr().unwrap(), mpsc::unbounded_channel());
    tokio::spawn(serve(listener, entry, Arc::new(Mutex::new(vec![secret(false)])), Doors::default(), move |link| drop(linked.send(link))));
    (address, links)
}

async fn from(source: &str, to: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind(format!("{source}:0").parse().unwrap()).unwrap();
    socket.connect(to).await.unwrap()
}

/// O aperto de mão e a primeira moldura, sem a qual o canal não se entrega.
async fn introduced(stream: TcpStream) -> Result<(conn::Reader, conn::Writer)> {
    let (reader, mut writer) = conn::dial(Box::new(stream), USB, &secret(true)).await?;
    writer.write(1, b"{}").await?;
    Ok((reader, writer))
}

/// Liga e faz o aperto de mão, como um nó emparelhado; devolve quanto demorou.
async fn paired(source: &str, to: SocketAddr, links: &mut mpsc::UnboundedReceiver<Connected>) -> Duration {
    let started = Instant::now();
    let stream = from(source, to).await;
    let dialed = introduced(stream).await.unwrap();
    assert!(timeout(Duration::from_secs(2), links.recv()).await.unwrap().is_some());
    drop(dialed);
    started.elapsed()
}

/// Ligações caladas, de uma ou de muitas origens, não tiram o lugar a outro nó.
#[tokio::test]
async fn silent_connections_do_not_keep_the_others_out() {
    let (address, mut links) = serving().await;
    let mut silent = vec![];
    for origin in 0..12 {
        for _ in 0..IN_LINE_AND_MORE {
            silent.push(from(&format!("127.0.1.{}", origin + 1), address).await);
        }
    }
    sleep(Duration::from_millis(100)).await;
    let took = paired("127.0.0.2", address, &mut links).await;
    assert!(took < Duration::from_secs(1), "{took:?}");
}

const IN_LINE_AND_MORE: usize = 20;

/// Quem não diz nada sai no prazo do aperto de mão, sem nunca o ter ocupado.
#[tokio::test]
async fn a_silent_connection_is_closed() {
    let (address, _links) = serving().await;
    let mut silent = from("127.0.0.1", address).await;
    let closed = timeout(FIRST_BYTES + Duration::from_secs(2), silent.read(&mut [0])).await;
    assert!(matches!(closed, Ok(Ok(0)) | Ok(Err(_))), "continuou aberta");
}

/// Um celular com Wi-Fi fraco: religa centenas de vezes, abre todos os canais de uma vez e
/// demora a dizer a primeira palavra. Nunca é recusado, mesmo com outra origem a encher a porta.
#[tokio::test]
async fn a_phone_on_weak_wifi_is_never_refused() {
    let (address, mut links) = serving().await;
    let mut silent = vec![];
    for _ in 0..48 {
        silent.push(from("127.0.0.9", address).await);
    }
    let mut times = vec![];
    for _ in 0..300 {
        times.push(paired("127.0.0.2", address, &mut links).await);
    }
    times.sort();
    eprintln!("aperto de mão: mediana {:?}, p99 {:?}, pior {:?}", times[150], times[297], times[299]);
    // Todos os canais de uma vez: mais do que os lugares da origem, e todos entram.
    let burst: Vec<_> = (0..14)
        .map(|_| {
            tokio::spawn(async move {
                let stream = from("127.0.0.2", address).await;
                introduced(stream).await.map(|_| ()).is_ok()
            })
        })
        .collect();
    for dial in burst {
        assert!(dial.await.unwrap());
    }
    for _ in 0..14 {
        assert!(timeout(Duration::from_secs(2), links.recv()).await.unwrap().is_some());
    }
    // A primeira palavra chega cinco segundos depois de a ligação abrir.
    let slow = from("127.0.0.2", address).await;
    sleep(Duration::from_secs(5)).await;
    let _slow = introduced(slow).await.unwrap();
    assert!(timeout(Duration::from_secs(2), links.recv()).await.unwrap().is_some());
}

/// Outro programa deste computador não faz passar por cabo o que traz da rede, nem pela porta
/// conhecida nem a dizer que é cabo.
#[tokio::test]
async fn the_loopback_alone_is_not_a_cable() {
    for (entry, medium) in [(Entry::Network, USB), (Entry::Network, NETWORK), (Entry::Cable, NETWORK)] {
        let (address, mut links) = serving_at(entry).await;
        if let Ok((_, mut writer)) = conn::dial(Box::new(from("127.0.0.1", address).await), medium, &secret(true)).await {
            let _ = writer.write(1, b"{}").await;
        }
        assert!(!matches!(timeout(Duration::from_millis(300), links.recv()).await, Ok(Some(_))), "declarou {medium}");
    }
}

/// Numa instalação sem Docker o painel traz por 127.0.0.1 o que vem da internet.
#[tokio::test]
async fn the_panel_on_the_same_computer_brings_the_gateway() {
    let (address, mut links) = serving_at(Entry::Network).await;
    let mut stream = from("127.0.0.1", address).await;
    tokio::io::AsyncWriteExt::write_all(&mut stream, b"BNGW\x00").await.unwrap();
    let (_reader, mut writer) = conn::dial(Box::new(stream), NETWORK, &secret(true)).await.unwrap();
    writer.write(1, b"{}").await.unwrap();
    let link = timeout(Duration::from_secs(2), links.recv()).await.unwrap().unwrap();
    assert_eq!(link.medium.kind, "gateway");
}
