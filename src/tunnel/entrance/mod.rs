//! A entrada dos serviços de outro computador: o painel (backend) deste computador pede aqui uma
//! ligação e o agente leva-a pela internet direta. Chega pela mesma porta das ligações do gateway,
//! mas cada uma prova que vem do painel, com uma chave derivada do emparelhamento: outro programa
//! ou outra pessoa deste computador não a consegue usar. O que passa já vai em TLS até ao outro nó.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

use super::{Tunnel, relay};

mod proof;
#[cfg(test)]
mod tests;

use proof::{PANEL, Talk};

/// Depois de `BNGW`: abrir uma ligação, ou perguntar se o outro nó está agora a usar os serviços
/// deste computador pela internet direta.
const OPEN: u8 = 2;
const ASK: u8 = 3;
/// Por que meios chegam agora as ligações deste nó: o painel aplica regras próprias a cada meio.
const MEDIA: u8 = 4;
const HEAD: usize = 5;
const PATIENCE: Duration = Duration::from_secs(3);

/// Um computador a cujos serviços se chega por aqui, ou um celular de que só se pergunta.
pub struct Door {
    /// Pode abrir-se uma ligação até ele.
    pub opens: bool,
    pub key: [u8; 32],
    pub tunnel: Arc<Tunnel>,
}

/// As entradas que valem agora, pelo identificador da sessão de serviços.
pub type Doors = Arc<Mutex<BTreeMap<[u8; 16], Door>>>;

/// O painel quer uma destas entradas? Só espreita: o resto fica por ler.
pub async fn wanted(stream: &TcpStream) -> bool {
    let mut head = [0; HEAD];
    let look = async {
        while stream.peek(&mut head).await.is_ok_and(|size| (1..HEAD).contains(&size)) {
            sleep(Duration::from_millis(1)).await;
        }
    };
    timeout(PATIENCE, look).await.is_ok() && [OPEN, ASK, MEDIA].contains(&head[HEAD - 1])
}

/// Confere quem pede, responde e, se for para abrir, deixa a ligação entregue ao túnel.
pub async fn attend(mut stream: TcpStream, doors: &Doors) -> Result<()> {
    let (kind, opens, tunnel, talk) = timeout(PATIENCE, prove(&mut stream, doors)).await.context("o painel não acabou o pedido")??;
    match kind {
        ASK => return Ok(stream.write_all(&talk.answer(tunnel.serves().into())).await?),
        MEDIA => return Ok(stream.write_all(&talk.answer(tunnel.arriving_by())).await?),
        _ => {}
    }
    let Some((id, arriving)) = opens.then(|| tunnel.enter()).flatten() else {
        stream.write_all(&talk.answer(0)).await?;
        return Ok(());
    };
    if stream.write_all(&talk.answer(1)).await.is_err() {
        tunnel.reset(id);
        bail!("o painel desistiu");
    }
    tokio::spawn(relay::carry(tunnel, id, stream, arriving));
    Ok(())
}

async fn prove(stream: &mut TcpStream, doors: &Doors) -> Result<(u8, bool, Arc<Tunnel>, Talk)> {
    let (mut head, mut id, mut theirs, mut proof) = ([0; HEAD], [0; 16], [0; 32], [0; 32]);
    stream.read_exact(&mut head).await?;
    stream.read_exact(&mut id).await?;
    stream.read_exact(&mut theirs).await?;
    let (key, opens, tunnel) = {
        let doors = doors.lock().unwrap();
        let door = doors.get(&id).context("nó sem esta entrada")?;
        (door.key, door.opens, door.tunnel.clone())
    };
    let mut mine = [0; 32];
    getrandom::fill(&mut mine).ok().context("o sistema não dá números aleatórios")?;
    stream.write_all(&mine).await?;
    let talk = Talk { key, asked: [&[head[HEAD - 1]][..], &id, &theirs, &mine].concat() };
    stream.read_exact(&mut proof).await?;
    ensure!(talk.proves(PANEL, &proof), "pedido de quem não é o painel");
    Ok((head[HEAD - 1], opens, tunnel, talk))
}
