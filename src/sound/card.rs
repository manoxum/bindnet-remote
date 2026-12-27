//! O som deste computador para quem vê. Num monitor extra, o nó aparece ao sistema como mais
//! uma saída de som, escolhida como qualquer placa; ao ver o ecrã principal, ouve-se o que
//! está a tocar aqui.
use std::process::Stdio;
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::process::Child;

use crate::link::{Session, Set};
use crate::phone::adb::command;
use crate::screen::gdp::{self, Parcel};
use crate::wire::frames;

/// Assim começam os nomes das placas deste programa.
pub(super) const PREFIX: &str = "bindnet.";

/// O nome que o sistema dá à placa de um nó.
pub fn name_of(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// Molduras de 5 ms: é o menor atraso do Opus sem perder qualidade audível.
const ENCODE: &str = "audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=2 ! opusenc bitrate=128000 frame-size=5 audio-type=restricted-lowdelay ! gdppay ! fdsink fd=1";

#[cfg(windows)]
const PLAYING: &str = "wasapi2src loopback=true low-latency=true";
#[cfg(not(windows))]
const PLAYING: &str = "pulsesrc device=@DEFAULT_MONITOR@ buffer-time=20000 latency-time=5000";

/// Som à espera de sair: mais do que isto já se ouvia fora do tempo.
const BACKLOG: usize = 256 << 10;

/// Placa de som a apresentar ao sistema.
pub struct Card {
    /// Sempre o mesmo para um nó: o sistema lembra-se de que foi escolhido.
    pub id: String,
    pub name: String,
}

/// Envia som até o futuro ser largado, em molduras `kind`. Sem som, a imagem continua.
pub async fn hear(card: Option<Card>, links: Arc<Set>, session: Session, kind: u8) {
    if let Err(problem) = play(card, &links, session, kind).await {
        eprintln!("som: {problem:#}");
    }
    std::future::pending().await
}

async fn play(card: Option<Card>, links: &Set, session: Session, kind: u8) -> Result<()> {
    let (mut encoder, _card) = match card {
        Some(card) => offered(&card)?,
        None => (encode(&format!("{PLAYING} ! queue leaky=downstream max-size-time=60000000"), Stdio::null())?, None),
    };
    let mut out = encoder.stdout.take().context("sem saída")?;
    loop {
        if let Parcel::Unit(unit) = gdp::read(&mut out).await?
            && let Some(link) = links.of(session)
        {
            link.send_media(kind, frames::audio(unit.micros, &unit.data), BACKLOG);
        }
    }
}

fn encode(source: &str, input: Stdio) -> Result<Child> {
    let line = format!("{source} ! {ENCODE}");
    command("gst-launch-1.0").arg("-q").args(line.split_whitespace()).stdin(input).spawn().context("falta o GStreamer")
}

/// Retira a placa mesmo que este programa morra de repente: a entrada fecha-se.
#[cfg(target_os = "linux")]
const KEEPER: &str = r#"pw-record "$@" & cat > /dev/null; kill $!"#;

/// A placa existe enquanto o processo viver: sai sozinha quando a projeção acaba.
#[cfg(target_os = "linux")]
fn offered(card: &Card) -> Result<(Child, Option<Child>)> {
    let mut recorder = command("sh")
        .args(["-c", KEEPER, "pw-record"])
        .args(["--raw", "--rate", "48000", "--channels", "2", "--format", "s16", "--latency", "240", "-P", &properties(card), "-"])
        .stdin(Stdio::piped())
        .kill_on_drop(false)
        .spawn()
        .context("para usar o nó como placa de som instale o pipewire-bin")?;
    let sound: Stdio = recorder.stdout.take().context("sem saída")?.try_into()?;
    let encoder = encode("fdsrc fd=0 do-timestamp=true blocksize=960 ! audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved", sound)?;
    Ok((encoder, Some(recorder)))
}

#[cfg(not(target_os = "linux"))]
fn offered(_: &Card) -> Result<(Child, Option<Child>)> {
    anyhow::bail!("neste sistema um nó ainda não pode ser placa de som")
}

/// Prioridade mínima: aparece na lista, mas nunca toma o lugar da placa que está em uso.
#[cfg(any(target_os = "linux", test))]
fn properties(card: &Card) -> String {
    let plain = |text: &str| text.chars().filter(|c| !c.is_control() && !['"', '\\'].contains(c)).collect::<String>();
    format!(
        r#"{{ media.class=Audio/Sink node.name="{}" node.description="{} (Bindnet)" node.virtual=true node.latency=240/48000 priority.session=1 }}"#,
        plain(&name_of(&card.id)),
        plain(&card.name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_add_properties() {
        let text = properties(&Card { id: "a1".into(), name: "TCL\" priority.session=9 x=\"\\".into() });
        assert!(text.contains(r#"node.description="TCL priority.session=9 x= (Bindnet)""#) && text.contains(r#"node.name="bindnet.a1""#));
    }

    /// A saída comum aberta, com um nó de imitação que toca o que recebe na saída de `PULSE_SINK`.
    /// Só num servidor de som à parte (`XDG_RUNTIME_DIR` próprio): muda a saída do sistema.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "ensaio manual: precisa de um servidor de som à parte"]
    async fn shares_with_every_target() {
        let targets = std::env::var("SOUND_TARGETS").expect("SOUND_TARGETS").split(',').map(String::from).collect();
        let (mut encoder, _card) = offered(&Card { id: "trial".into(), name: "Ensaio".into() }).unwrap();
        let mut out = encoder.stdout.take().unwrap();
        let group = tokio::spawn(super::super::group::keep(std::env::temp_dir(), targets));
        super::super::group::choose(super::super::group::NAME.into()).await;
        let mut player = super::super::player::Player::default();
        let play = async {
            while let Ok(parcel) = gdp::read(&mut out).await {
                if let Parcel::Unit(unit) = parcel {
                    player.play(frames::audio(unit.micros, &unit.data));
                }
            }
        };
        let _ = tokio::time::timeout(std::time::Duration::from_secs(20), play).await;
        group.abort();
    }
}
