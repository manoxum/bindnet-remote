//! Um fluxo QUIC como se fosse uma ligação TCP: por aqui passa o aperto de mão do acordo e, com quem
//! não separa a imagem dos gestos, a sessão inteira.
use std::io::{Error, Result};
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use quinn::{Connection, RecvStream, SendStream};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Instant, Sleep, sleep};

/// O que se entrega além do que a rede leva de cada vez: o resto espera na fila do canal, onde as
/// teclas passam à frente.
const SPARE: u64 = 16 << 10;
/// De quanto em quanto se vê se a rede passou a levar mais.
const LOOK: Duration = Duration::from_millis(4);

/// A biblioteca só guarda para enviar o que a rede leva agora.
pub fn follow(connection: &Connection) {
    connection.set_send_window(connection.stats().path.cwnd + SPARE);
}

pub struct Stream {
    pub connection: Connection,
    send: SendStream,
    receive: RecvStream,
    look: Pin<Box<Sleep>>,
}

impl Stream {
    pub(crate) fn new(connection: Connection, send: SendStream, receive: RecvStream) -> Stream {
        Stream { connection, send, receive, look: Box::pin(sleep(LOOK)) }
    }
}

impl AsyncRead for Stream {
    fn poll_read(mut self: Pin<&mut Self>, context: &mut Context, buffer: &mut ReadBuf) -> Poll<Result<()>> {
        AsyncRead::poll_read(Pin::new(&mut self.receive), context, buffer)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(mut self: Pin<&mut Self>, context: &mut Context, data: &[u8]) -> Poll<Result<usize>> {
        loop {
            follow(&self.connection);
            if let Poll::Ready(done) = Pin::new(&mut self.send).poll_write(context, data) {
                return Poll::Ready(done.map_err(Error::from));
            }
            // Cheio: a janela pode crescer sem ninguém o dizer.
            if self.look.is_elapsed() {
                self.look.as_mut().reset(Instant::now() + LOOK);
            }
            ready!(self.look.as_mut().poll(context));
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context) -> Poll<Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Result<()>> {
        AsyncWrite::poll_shutdown(Pin::new(&mut self.send), context)
    }
}
