//! Ligações que o painel deste computador traz da internet, pelo gateway de um dos nós. Ele só
//! leva os bytes: quem está do outro lado prova quem é no aperto de mão, como em qualquer canal.
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

use super::{Connected, claim};
use crate::link::Medium;
use crate::wire::conn::{self, NETWORK, Secret};

const MAGIC: &[u8] = b"BNGW";
const PATIENCE: Duration = Duration::from_secs(5);

/// O painel diz primeiro que a ligação veio da internet.
pub async fn announced(stream: &TcpStream) -> bool {
    let mut head = [0; 4];
    let look = async {
        while stream.peek(&mut head).await.is_ok_and(|size| (1..4).contains(&size)) {
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, look).await.is_ok() && head == MAGIC
}

pub async fn join(mut stream: TcpStream, find: impl Fn(&[u8; 16]) -> Option<Secret>) -> Result<Connected> {
    let mut head = [0; 5];
    // Sem prazo, quem enviasse só «BNGW» ficava com um dos 16 lugares do aperto de mão para sempre.
    timeout(PATIENCE, stream.read_exact(&mut head)).await.context("pedido do painel incompleto")??;
    let medium = Medium { kind: "gateway", name: "Internet (gateway)".into() };
    let connected = |node, reader, writer, dialed| Connected {
        node,
        reader,
        writer,
        medium: medium.clone(),
        path: "gateway".into(),
        remote: "gateway".into(),
        dialed,
        ends: None,
        flows: None,
    };
    match head[4] {
        // O outro nó veio até aqui.
        0 => {
            let (reader, writer, node, said) = conn::accept(Box::new(stream), find).await?;
            claim::settle(said, medium.clone())?;
            Ok(connected(node, conn::confirmed(reader).await?, writer, false))
        }
        // O painel foi até ao outro nó: fala este agente primeiro.
        1 => {
            let mut node = [0; 16];
            timeout(PATIENCE, stream.read_exact(&mut node)).await??;
            let secret = find(&node).context("nó sem acordo válido")?;
            let (reader, writer) = conn::dial(Box::new(stream), NETWORK, &secret).await?;
            Ok(connected(node, reader, writer, true))
        }
        _ => bail!("pedido desconhecido do painel"),
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    use super::*;

    fn secret(issuer: bool) -> Secret {
        Secret { id: [7; 16], key: [1; 32], issuer }
    }

    async fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (a, b) = tokio::join!(TcpStream::connect(listener.local_addr().unwrap()), listener.accept());
        (a.unwrap(), b.unwrap().0)
    }

    /// O painel de cada lado leva os bytes; os dois agentes falam cifrado por cima.
    #[tokio::test]
    async fn two_agents_meet_through_the_panels() {
        let ((mut here, mine), (mut there, theirs)) = (pair().await, pair().await);
        here.write_all(b"BNGW\x01").await.unwrap();
        here.write_all(&[7; 16]).await.unwrap();
        there.write_all(b"BNGW\x00").await.unwrap();
        assert!(announced(&mine).await && announced(&theirs).await);
        tokio::spawn(async move { tokio::io::copy_bidirectional(&mut here, &mut there).await });
        // Quem ligou apresenta-se logo: é isso que confirma o canal do outro lado.
        let first = async {
            let mut a = join(mine, |_| Some(secret(true))).await.unwrap();
            a.writer.write(5, b"ola").await.unwrap();
            a
        };
        let (a, b) = tokio::join!(first, join(theirs, |_| Some(secret(false))));
        let mut b = b.unwrap();
        assert!(a.dialed && !b.dialed && a.medium.kind == "gateway" && a.path == b.path);
        assert_eq!(b.reader.read().await.unwrap(), (5, b"ola".to_vec()));
    }

    #[tokio::test]
    async fn an_ordinary_connection_is_left_untouched() {
        let (mut here, mut mine) = pair().await;
        here.write_all(b"BNRC\x01").await.unwrap();
        assert!(!announced(&mine).await);
        let mut head = [0; 5];
        mine.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"BNRC\x01");
        drop(here);
        assert!(!announced(&mine).await);
    }
}
