//! O micro do celular como fonte do PipeWire.
use std::io::Write;
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::Stdio;

use anyhow::{Context, Result};
use tokio::io::AsyncReadExt;
use tokio::process::Child;

use super::feed::Feed;
use super::{Card, support};
use crate::hub::Task;
use crate::phone::adb::command;
use crate::wire::cards::Piece;

const CAPS: &str = "audio/x-opus, rate=(int)48000, channels=(int)1, channel-mapping-family=(int)0, stream-count=(int)1, coupled-count=(int)0";
const DECODE: &str = "fdsrc fd=0 ! gdpdepay ! opusdec ! audioconvert ! audio/x-raw,format=S16LE,rate=48000,channels=1 ! fdsink fd=1 sync=false";

/// Som à espera de ser usado (10 ms): mais do que isto só atrasava a conversa. Sem ninguém a
/// gravar, a fila enche e o som é largado.
const WAITING: i32 = 960;

/// O som entra pelo descritor 1 e a entrada comum só serve para saber que este programa morreu:
/// ao fechar-se a entrada, o `pw-play` só saía depois de alguém gravar o que falta.
const KEEPER: &str = r#"pw-play "$@" <&1 >/dev/null & cat > /dev/null; kill $!"#;

pub struct Microphone {
    feed: Option<Feed>,
    decoder: Child,
    /// Ao largar-se, fecha a entrada e a fonte sai.
    _source: Child,
    _pump: Task,
}

impl Microphone {
    pub fn start(card: &Card) -> Result<Microphone> {
        let (hear, mut say) = std::io::pipe()?;
        // Uma página é o mínimo do sistema; o que se deixa à espera é menos (WAITING).
        unsafe { libc::fcntl(say.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
        let source = command("sh")
            .args(["-c", KEEPER, "pw-play", "--raw", "--rate", "48000", "--channels", "1", "--format", "s16", "--latency", "240"])
            .args(["-P", &properties(card), "-"])
            .stdin(Stdio::piped())
            .stdout(OwnedFd::from(hear))
            .kill_on_drop(false)
            .spawn()
            .context(support::NO_PIPEWIRE)?;
        let mut decoder = command("gst-launch-1.0").arg("-q").args(DECODE.split(' ')).stdin(Stdio::piped()).spawn().context(support::NO_GSTREAMER)?;
        let mut sound = decoder.stdout.take().context("sem saída")?;
        let pump = Task::spawn(async move {
            let mut block = [0; 960];
            while sound.read_exact(&mut block).await.is_ok() {
                if waiting(&say) <= WAITING && say.write_all(&block).is_err() {
                    return;
                }
            }
        });
        Ok(Microphone { feed: None, decoder, _source: source, _pump: pump })
    }

    pub async fn push(&mut self, piece: &Piece<'_>) -> Result<()> {
        let feed = match &mut self.feed {
            Some(feed) => feed,
            None => self.feed.insert(Feed::open(self.decoder.stdin.take().context("sem entrada")?, CAPS).await?),
        };
        feed.push(piece.micros, piece.data).await
    }
}

/// Octetos escritos que ainda ninguém leu.
fn waiting(pipe: &impl AsRawFd) -> i32 {
    let mut count = 0;
    unsafe { libc::ioctl(pipe.as_raw_fd(), libc::FIONREAD, &mut count) };
    count
}

/// Prioridade mínima: aparece na lista, mas nunca toma o lugar do micro que está em uso.
fn properties(card: &Card) -> String {
    format!(
        r#"{{ media.class=Audio/Source node.name="{}" node.description="{}" node.virtual=true node.latency=240/48000 priority.session=1 }}"#,
        card.node(),
        card.title()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_add_properties() {
        let text = properties(&Card { device: "microphone".into(), id: "a1".into(), name: "TCL\" priority.session=9 x=\"\\".into() });
        assert!(text.contains(r#"node.description="TCL priority.session=9 x= (Bindnet)""#) && text.contains(r#"node.name="bindnet.microphone.a1""#));
    }
}
