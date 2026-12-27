//! Espera por espaço num socket. Cada ligação tem a sua: o socket só acorda o último que lhe
//! perguntou diretamente, e as outras ligações que o partilham ficavam paradas.
use std::fmt::{Debug, Formatter};
use std::io::Result;
use std::pin::Pin;
use std::task::{Context, Poll};

use quinn::UdpPoller;

type Wait = Pin<Box<dyn Future<Output = Result<()>> + Send + Sync>>;

pub struct Writable<F> {
    wait: F,
    now: Option<Wait>,
}

impl<F: Fn() -> Wait> Writable<F> {
    pub fn new(wait: F) -> Writable<F> {
        Writable { wait, now: None }
    }
}

impl<F: Fn() -> Wait + Send + Sync + Unpin + 'static> UdpPoller for Writable<F> {
    fn poll_writable(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Result<()>> {
        if self.now.is_none() {
            self.now = Some((self.wait)());
        }
        let done = self.now.as_mut().map_or(Poll::Ready(Ok(())), |now| now.as_mut().poll(context));
        if done.is_ready() {
            self.now = None;
        }
        done
    }
}

impl<F> Debug for Writable<F> {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        f.write_str("Writable")
    }
}
