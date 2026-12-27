use std::process::Stdio;

use anyhow::{Context, Result};
use tokio::process::Child;
use tokio::task::spawn_blocking;

use super::Card;
use super::feed::Feed;
use super::support::{self, Loopback};
use crate::phone::adb::command;
use crate::wire::cards::{DeviceInfo, Piece};

const CAPS: &str = "video/x-h264, stream-format=(string)byte-stream, alignment=(string)au";

pub struct Camera {
    feed: Option<Feed>,
    turns: u8,
    process: Child,
    /// Fica reservado para esta câmara enquanto ela existir.
    loopback: Option<Loopback>,
}

impl Camera {
    pub async fn start(card: &Card, info: &DeviceInfo) -> Result<Camera> {
        // Perguntar ao GStreamer demora: nunca no fio que leva os gestos.
        let (decoder, loopback) = spawn_blocking(|| (support::decoder(), support::loopback())).await?;
        let decoder = decoder.context(support::NO_DECODER)?;
        let line = pipeline(decoder, card, info, loopback.as_ref().map(|found| found.path.as_str()));
        let process = command("gst-launch-1.0").arg("-q").args(line).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().context(support::NO_GSTREAMER)?;
        Ok(Camera { feed: None, turns: 0, process, loopback })
    }

    pub fn method(&self) -> &'static str {
        if self.loopback.is_some() { "v4l2" } else { "pipewire" }
    }

    pub async fn push(&mut self, piece: &Piece<'_>) -> Result<()> {
        let feed = match &mut self.feed {
            Some(feed) => feed,
            None => self.feed.insert(Feed::open(self.process.stdin.take().context("sem entrada")?, CAPS).await?),
        };
        if piece.turns != self.turns {
            feed.turn(piece.turns).await?;
            self.turns = piece.turns;
        }
        feed.push(piece.micros, piece.data).await
    }
}

/// O tamanho fica o do começo: um programa com a câmara aberta não aguenta que ela mude a meio.
/// De pé, a imagem fica ao centro com barras.
fn pipeline(decoder: &str, card: &Card, info: &DeviceInfo, loopback: Option<&str>) -> Vec<String> {
    let line = format!(
        "fdsrc fd=0 ! gdpdepay ! h264parse ! {decoder} ! videoflip video-direction=auto ! videoconvertscale add-borders=true ! \
         video/x-raw,format=YUY2,width={},height={},pixel-aspect-ratio=1/1 ! queue leaky=downstream max-size-buffers=1 ! identity drop-allocation=true !",
        info.width, info.height
    );
    let mut line: Vec<String> = line.split_whitespace().map(String::from).collect();
    match loopback {
        Some(path) => line.extend(["v4l2sink".into(), format!("device={path}"), "sync=false".into()]),
        None => {
            // Sem `drop-allocation`, o descodificador fica sem memória onde escrever e a imagem engasga.
            let properties = format!(
                r#"stream-properties="props,media.class=Video/Source,media.role=Camera,node.name=(string)\"{}\",node.description=(string)\"{}\",priority.session=1""#,
                card.node(),
                card.title()
            );
            line.extend(["pipewiresink".into(), "mode=provide".into(), "sync=false".into(), "async=false".into(), properties]);
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_add_properties() {
        let card = Card { device: "camera".into(), id: "a1".into(), name: "TCL\",x=1 ! filesink \\".into() };
        let info = DeviceInfo { width: 1280, height: 720, ..DeviceInfo::default() };
        let line = pipeline("avdec_h264", &card, &info, None);
        assert!(line.last().unwrap().contains(r#"node.description=(string)\"TCL,x=1 ! filesink  (Bindnet)\""#), "{line:?}");
        assert!(line.contains(&"video/x-raw,format=YUY2,width=1280,height=720,pixel-aspect-ratio=1/1".into()));
        let line = pipeline("avdec_h264", &card, &info, Some("/dev/video9"));
        assert!(line.ends_with(&["v4l2sink".into(), "device=/dev/video9".into(), "sync=false".into()]));
    }
}
