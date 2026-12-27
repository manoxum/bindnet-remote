//! A entrada dos serviços de outro computador, com sockets verdadeiros e o canal simulado.
use tokio::net::TcpListener;

use super::super::tests::{MB, echo, road};
use super::*;

const ID: [u8; 16] = [4; 16];
const KEY: [u8; 32] = [9; 32];

struct Node {
    tunnel: Arc<Tunnel>,
    doors: Doors,
}

async fn node(issuer: bool) -> Node {
    let tunnel = Tunnel::between_computers(issuer, echo().await);
    tokio::spawn(tunnel.clone().pump());
    let doors = Doors::default();
    doors.lock().unwrap().insert(ID, Door { opens: true, key: KEY, tunnel: tunnel.clone() });
    Node { tunnel, doors }
}

/// O que o painel escreve; devolve a ligação e a resposta assinada, se houve.
async fn ask(node: &Node, kind: u8, id: [u8; 16], key: [u8; 32]) -> (TcpStream, Option<bool>) {
    let (stream, said) = said(node, kind, id, key).await;
    (stream, said.map(|said| said == 1))
}

async fn said(node: &Node, kind: u8, id: [u8; 16], key: [u8; 32]) -> (TcpStream, Option<u8>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (stream, accepted) = tokio::join!(TcpStream::connect(listener.local_addr().unwrap()), listener.accept());
    let (mut stream, doors) = (stream.unwrap(), node.doors.clone());
    tokio::spawn(async move {
        let accepted = accepted.unwrap().0;
        assert!(wanted(&accepted).await);
        let _ = attend(accepted, &doors).await;
    });
    let mine = [5; 32];
    stream.write_all(&[b"BNGW", &[kind][..], &id, &mine].concat()).await.unwrap();
    let mut theirs = [0; 32];
    if stream.read_exact(&mut theirs).await.is_err() {
        return (stream, None);
    }
    let talk = Talk { key, asked: [&[kind][..], &id, &mine, &theirs].concat() };
    stream.write_all(&talk.sign(PANEL)).await.unwrap();
    let mut answer = [0; 33];
    if stream.read_exact(&mut answer).await.is_err() {
        return (stream, None);
    }
    assert_eq!(talk.answer(answer[0]), answer);
    (stream, Some(answer[0]))
}

#[tokio::test]
async fn the_panel_reaches_the_other_computer_and_each_side_knows_it() {
    let (a, b) = (node(true).await, node(false).await);
    // Sem canal responde logo que não, para o pedido seguir pelo gateway.
    assert_eq!(ask(&a, OPEN, ID, KEY).await.1, Some(false));
    let _road = road("internet", 10 * MB, 5, &a.tunnel, &b.tunnel).await;
    assert_eq!(ask(&b, ASK, ID, KEY).await.1, Some(false), "ninguém o está a usar");
    let (mut stream, opened) = ask(&a, OPEN, ID, KEY).await;
    assert_eq!(opened, Some(true));
    let sent: Vec<u8> = (0..MB).map(|i| (i * 7) as u8).collect();
    let mut back = vec![0; MB];
    let (mut from, mut to) = stream.split();
    let (wrote, read) = tokio::join!(to.write_all(&sent), from.read_exact(&mut back));
    assert!(wrote.is_ok() && read.is_ok() && back == sent);
    // Quem atende vê a ligação do outro; quem a abriu não a conta como do outro.
    assert_eq!((ask(&b, ASK, ID, KEY).await.1, ask(&a, ASK, ID, KEY).await.1), (Some(true), Some(false)));
    drop(stream);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(ask(&b, ASK, ID, KEY).await.1, Some(false), "a ligação já acabou");
}

/// Outro programa deste computador, sem a chave, não abre nada nem fica a saber nada.
#[tokio::test]
async fn nobody_else_gets_in() {
    let (a, b) = (node(true).await, node(false).await);
    let _road = road("internet", 10 * MB, 1, &a.tunnel, &b.tunnel).await;
    assert_eq!(ask(&a, OPEN, ID, [8; 32]).await.1, None);
    assert_eq!(ask(&a, ASK, ID, [8; 32]).await.1, None);
    assert_eq!(ask(&a, OPEN, [1; 16], KEY).await.1, None);
    // Revogado: a entrada deixa de existir.
    a.doors.lock().unwrap().clear();
    assert_eq!(ask(&a, OPEN, ID, KEY).await.1, None);
    // Nem o que o agente respondeu serve de prova do painel, nem uma prova serve duas vezes.
    let talk = |mine: u8| Talk { key: KEY, asked: vec![mine] };
    assert!(talk(1).proves(PANEL, &talk(1).sign(PANEL)));
    assert!(!talk(2).proves(PANEL, &talk(1).sign(PANEL)) && !talk(1).proves("agente", &talk(1).sign(PANEL)));
    assert!(!talk(1).proves(PANEL, &talk(1).answer(1)[1..]) && !talk(1).proves(PANEL, &[]));
}

/// Um celular: o painel só pergunta por que meio chega, e não abre ligações até ele.
#[tokio::test]
async fn the_panel_learns_how_a_phone_arrives() {
    let (phone, computer) = (node(true).await, node(false).await);
    computer.doors.lock().unwrap().get_mut(&ID).unwrap().opens = false;
    let _road = road("rede", 10 * MB, 1, &phone.tunnel, &computer.tunnel).await;
    assert_eq!(ask(&computer, OPEN, ID, KEY).await.1, Some(false));
    assert_eq!(said(&computer, MEDIA, ID, KEY).await.1, Some(0), "nada aberto, nada se diz");
    let (mut stream, opened) = ask(&phone, OPEN, ID, KEY).await;
    assert_eq!(opened, Some(true));
    stream.write_all(b"ola").await.unwrap();
    stream.read_exact(&mut [0; 3]).await.unwrap();
    assert_eq!(said(&computer, MEDIA, ID, KEY).await.1, Some(crate::link::Media::bit("network")));
    assert_eq!(said(&computer, MEDIA, ID, [8; 32]).await.1, None);
}

/// O canal cala-se a meio: quem espera é largado depressa e a entrada fecha-se logo aos seguintes.
#[tokio::test(flavor = "current_thread")]
async fn a_silent_channel_lets_go() {
    let (a, b) = (node(true).await, node(false).await);
    let road = road("internet", 10 * MB, 1, &a.tunnel, &b.tunnel).await;
    let (mut stream, opened) = ask(&a, OPEN, ID, KEY).await;
    assert_eq!(opened, Some(true));
    // Um pedido já entregue, à espera de resposta: nada por enviar mostra a queda.
    stream.write_all(b"ola").await.unwrap();
    stream.read_exact(&mut [0; 3]).await.unwrap();
    sleep(Duration::from_millis(300)).await;
    road.frozen.store(true, std::sync::atomic::Ordering::Relaxed);
    let started = tokio::time::Instant::now();
    let ended = timeout(Duration::from_secs(12), stream.read(&mut [0; 8])).await.expect("ficou pendurada");
    assert!(matches!(ended, Ok(0) | Err(_)) && started.elapsed() > Duration::from_secs(5));
    assert_eq!(ask(&a, OPEN, ID, KEY).await.1, Some(false));
}
