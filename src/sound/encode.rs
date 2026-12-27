//! O som passa pelo GStreamer, que o comprime, e segue logo para o outro nó.
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Child;

use crate::link::{Session, Set};
use crate::screen::gdp::{self, Parcel};
use crate::screen::gst;
use crate::wire::frames;

/// Molduras de 5 ms: é o menor atraso do Opus sem perder qualidade audível.
const ENCODE: &str = "audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=2 ! opusenc bitrate=128000 frame-size=5 audio-type=restricted-lowdelay ! gdppay ! fdsink fd=1";

/// Um GStreamer a comprimir o que tira de `source`.
pub struct Encoder {
    pub running: Child,
    line: String,
}

impl Encoder {
    pub fn start(source: &str, input: Stdio) -> Result<Encoder> {
        let line = format!("{source} ! {ENCODE}");
        let running = gst::launch(&line).stdin(input).spawn().context(gst::MISSING)?;
        Ok(Encoder { running, line })
    }

    /// Envia até o GStreamer parar, em molduras `kind`; `heard` diz se chegou a sair som. O que
    /// `wanted` recusar perde-se.
    pub async fn forward(mut self, links: &Set, session: Session, kind: u8, heard: &mut bool, wanted: impl Fn() -> bool) -> Result<()> {
        let mut out = self.running.stdout.take().context("sem saída")?;
        loop {
            match gdp::read(&mut out).await {
                Ok(Parcel::Unit(unit)) => {
                    *heard = true;
                    if wanted()
                        && let Some(link) = links.of(session)
                    {
                        link.send_media(kind, frames::audio(unit.micros, &unit.data), super::BACKLOG);
                    }
                }
                Ok(Parcel::Caps(_)) => {}
                Err(_) => bail!(gst::explain(&self.line).await),
            }
        }
    }
}
