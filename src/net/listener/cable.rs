//! A porta por onde o app chega pelo cabo USB. Só o `adb reverse` a conhece, e só se pede a um
//! aparelho ligado por USB: chegar por ela é a prova do cabo. A porta conhecida (8533) em 127.0.0.1
//! não prova nada, porque qualquer programa deste computador lá pode trazer outra ligação.
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU16, Ordering};

use anyhow::Result;
use tokio::net::TcpListener;

use crate::link::Medium;

/// 0 = ainda não há.
static PORT: AtomicU16 = AtomicU16::new(0);

/// O sistema escolhe a porta: é outra de cada vez que o agente arranca.
pub async fn bind() -> Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    PORT.store(listener.local_addr()?.port(), Ordering::Relaxed);
    Ok(listener)
}

pub fn port() -> Option<u16> {
    Some(PORT.load(Ordering::Relaxed)).filter(|port| *port != 0)
}

pub fn medium() -> Medium {
    Medium { kind: "usb", name: "USB (adb)".into() }
}
