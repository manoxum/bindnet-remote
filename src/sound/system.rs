//! O que está a tocar neste computador, para quem o ouve noutro lado.
#[cfg(target_os = "linux")]
use std::process::Stdio;

use anyhow::Result;

#[cfg(target_os = "linux")]
use super::encode::Encoder;
use crate::link::{Session, Set};

#[cfg(target_os = "linux")]
const QUEUE: &str = "queue leaky=downstream max-size-time=60000000";

#[cfg(target_os = "linux")]
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    let source = format!("pulsesrc device=@DEFAULT_MONITOR@ buffer-time=20000 latency-time=5000 ! {QUEUE}");
    Encoder::start(&source, Stdio::null())?.forward(links, session, kind, &mut false, || true).await
}

/// Capta pelo próprio Windows, sem nada instalado (ver `win`).
#[cfg(windows)]
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    super::win::listen(links, session, kind).await
}
