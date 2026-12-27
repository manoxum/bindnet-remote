//! O que está a tocar neste computador, para quem o ouve noutro lado.
use std::process::Stdio;

use anyhow::Result;

use super::encode::Encoder;
use crate::link::{Session, Set};

const QUEUE: &str = "queue leaky=downstream max-size-time=60000000";

#[cfg(target_os = "linux")]
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    let source = format!("pulsesrc device=@DEFAULT_MONITOR@ buffer-time=20000 latency-time=5000 ! {QUEUE}");
    Encoder::start(&source, Stdio::null())?.forward(links, session, kind, &mut false, || true).await
}

/// Tocar aqui o som de outro nó e enviar-lhe o que toca aqui dava voltas sem fim. A partir da
/// compilação 20348 o Windows tira da captura o som deste programa e dos que ele lança; antes
/// disso, cala-se a captura enquanto se toca o de outro nó.
#[cfg(windows)]
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    let without_us = format!("loopback-mode=exclude-process-tree loopback-target-pid={}", std::process::id());
    let start = |options: &str| Encoder::start(&format!("wasapi2src loopback=true {options} low-latency=true ! {QUEUE}"), Stdio::null());
    let mut heard = false;
    let result = start(&without_us)?.forward(links, session, kind, &mut heard, || true).await;
    if heard {
        return result;
    }
    start("")?.forward(links, session, kind, &mut heard, || !super::player::playing()).await
}
