use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::flows::Tunnel;
use super::hello;

const CONNECT: Duration = Duration::from_secs(5);
const READ: usize = 16 << 10;

/// Aonde o outro lado chega e, se for TLS com nome obrigatório, com que nome tem de abrir.
#[derive(Clone, Copy)]
pub struct Target {
    pub address: SocketAddr,
    pub tls_name: Option<&'static str>,
}

impl From<SocketAddr> for Target {
    fn from(address: SocketAddr) -> Target {
        Target { address, tls_name: None }
    }
}

/// Junta o princípio da ligação até se ver com que nome abre. Uma vez por ligação.
async fn opening(arriving: &mut UnboundedReceiver<Vec<u8>>, name: &str) -> Option<Vec<u8>> {
    let mut first = Vec::new();
    loop {
        first.extend(arriving.recv().await?);
        if let Some(named) = hello::opens_as(&first, name) {
            return named.then_some(first);
        }
    }
}

/// Atende uma ligação que o outro lado abriu.
pub async fn serve(tunnel: Arc<Tunnel>, id: u32, target: Target, mut arriving: UnboundedReceiver<Vec<u8>>) {
    let first = match target.tls_name {
        Some(name) => match timeout(CONNECT, opening(&mut arriving, name)).await {
            Ok(Some(first)) => first,
            _ => return tunnel.reset(id),
        },
        None => Vec::new(),
    };
    match timeout(CONNECT, TcpStream::connect(target.address)).await {
        Ok(Ok(mut stream)) => {
            if stream.write_all(&first).await.is_err() {
                return tunnel.reset(id);
            }
            tunnel.consumed(id, first.len());
            carry(tunnel, id, stream, arriving).await
        }
        _ => tunnel.reset(id),
    }
}

/// Liga um socket local à ligação, nos dois sentidos, até ambos acabarem.
pub async fn carry(tunnel: Arc<Tunnel>, id: u32, stream: TcpStream, mut arriving: UnboundedReceiver<Vec<u8>>) {
    let _ = stream.set_nodelay(true);
    // Já acabou antes de se chegar aqui.
    let Some(cut) = tunnel.cut_of(id) else { return };
    let (mut from, mut to) = stream.into_split();
    let up = async {
        loop {
            let mut data = Vec::with_capacity(READ);
            match from.read_buf(&mut data).await {
                Ok(0) => {
                    tunnel.finish(id);
                    return true;
                }
                Ok(_) if tunnel.write(id, data).await => {}
                _ => return false,
            }
        }
    };
    let down = async {
        while let Some(data) = arriving.recv().await {
            if to.write_all(&data).await.is_err() {
                return false;
            }
            tunnel.consumed(id, data.len());
        }
        to.shutdown().await.is_ok()
    };
    // Uma falha num sentido acaba com os dois; um fim normal espera pelo outro.
    let both = async { tokio::try_join!(async { up.await.then_some(()).ok_or(()) }, async { down.await.then_some(()).ok_or(()) }) };
    // Uma aplicação que não lê não pode prender o que já não vai receber.
    let ended = tokio::select! {
        ended = both => ended,
        _ = cut.notified() => return,
    };
    if ended.is_err() {
        tunnel.reset(id);
    }
}
