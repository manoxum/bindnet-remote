//! Já ligado: diz quem é e abre a porta local. Só este telefone a ouve, e cada ligação tem de
//! começar pelo segredo, para outro app não se servir dela.
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use quinn::Connection;
use tokio::io::{AsyncReadExt, copy_bidirectional, join};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::time::timeout;

use super::{Door, State};

const PATIENCE: Duration = Duration::from_secs(5);
const MOST: usize = 32;
const HELLO: usize = 4 << 10;

pub async fn serve(connection: Connection, hello: &str, state: &watch::Sender<State>) -> Result<()> {
    timeout(PATIENCE, introduce(&connection, hello)).await.context("o computador não se apresentou")??;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let mut token = [0; 16];
    getrandom::fill(&mut token).ok().context("o sistema não dá números aleatórios")?;
    let door = Door { port: listener.local_addr()?.port(), token };
    state.send_modify(|now| now.door = Some(door));
    let turns = Arc::new(Semaphore::new(MOST));
    loop {
        tokio::select! {
            _ = connection.closed() => return Ok(()),
            accepted = listener.accept() => {
                let (local, _) = accepted?;
                let Ok(turn) = turns.clone().try_acquire_owned() else { continue };
                let connection = connection.clone();
                tokio::spawn(async move {
                    let _turn = turn;
                    let _ = carry(local, token, connection).await;
                });
            }
        }
    }
}

async fn introduce(connection: &Connection, hello: &str) -> Result<()> {
    let (mut send, mut receive) = connection.open_bi().await?;
    send.write_all(hello.as_bytes()).await?;
    send.write_all(b"\n").await?;
    let (mut said, mut buffer) = (vec![], [0; 512]);
    while !said.contains(&b'\n') {
        let Some(size) = receive.read(&mut buffer).await? else { break };
        said.extend_from_slice(&buffer[..size]);
        if said.len() > HELLO {
            bail!("apresentação grande demais");
        }
    }
    if said.is_empty() {
        bail!("o computador recusou a ligação");
    }
    let _ = send.finish();
    Ok(())
}

async fn carry(mut local: TcpStream, token: [u8; 16], connection: Connection) -> Result<()> {
    let mut shown = [0; 16];
    timeout(PATIENCE, local.read_exact(&mut shown)).await??;
    // Sem parar no primeiro octeto diferente.
    if shown.iter().zip(token).fold(0, |differ, (a, b)| differ | (a ^ b)) != 0 {
        bail!("segredo errado");
    }
    local.set_nodelay(true)?;
    let (send, receive) = connection.open_bi().await?;
    copy_bidirectional(&mut local, &mut join(receive, send)).await?;
    Ok(())
}
