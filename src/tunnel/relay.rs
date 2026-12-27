use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::flows::Tunnel;

const CONNECT: Duration = Duration::from_secs(5);
const READ: usize = 16 << 10;

/// Atende uma ligação que o outro lado abriu.
pub async fn serve(tunnel: Arc<Tunnel>, id: u32, target: SocketAddr, arriving: UnboundedReceiver<Vec<u8>>) {
    match timeout(CONNECT, TcpStream::connect(target)).await {
        Ok(Ok(stream)) => carry(tunnel, id, stream, arriving).await,
        _ => tunnel.reset(id),
    }
}

/// Liga um socket local à ligação, nos dois sentidos, até ambos acabarem.
pub async fn carry(tunnel: Arc<Tunnel>, id: u32, stream: TcpStream, mut arriving: UnboundedReceiver<Vec<u8>>) {
    let _ = stream.set_nodelay(true);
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
    if both.await.is_err() {
        tunnel.reset(id);
    }
}
