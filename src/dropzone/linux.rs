//! No GNOME: a extensão diz se há um botão premido quando o rato bate na borda e põe lá a faixa,
//! que é uma janela GTK 4 (só ela recebe um arrasto de ficheiros no Wayland).
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use serde::Deserialize;

use super::{Given, Zone};
use crate::appwindow::linux::strip;
use crate::wire::frames::Side;

const SCRIPT: &str = include_str!("strip.py");
/// O Python da distribuição é o que tem as ligações ao GTK.
const PYTHON: &str = "/usr/bin/python3";
/// A faixa fecha-se sozinha bem antes; isto é só a rede de segurança.
const LONGEST: Duration = Duration::from_secs(90);

/// As bordas já só levam rato quando há um nó do outro lado.
pub fn aim(_sides: impl IntoIterator<Item = Side>) {}

/// A resposta chega como `Moved::Held`, e só se houver botão premido.
pub fn ask(side: Side) {
    strip::ask(side);
}

pub fn dismiss() {}

/// Aqui a faixa só se abre quando o centro pede: não há nada a marcar.
pub fn carrying(_on: bool) {}

pub fn released() {}

pub fn can_carry() -> bool {
    strip::can_carry()
}

/// Um Escape da própria extensão: o compositor cancela o arrasto que o programa tinha começado.
pub fn cancel_drag() {
    strip::escape();
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Said {
    Drop(Vec<PathBuf>),
    Carry(Vec<PathBuf>),
    Unused(serde::de::IgnoredAny),
    Caught(Vec<PathBuf>),
    /// Já tem os caminhos: que se cancele o arrasto.
    Escape(serde::de::IgnoredAny),
}

/// A extensão que respondeu sabe desenhar a referência e dizer onde foi largada.
pub fn can_take() -> bool {
    strip::can_ghost()
}

/// `size`: o esqueleto de uma janela, em milésimos do ecrã.
pub fn ghost(label: String, local: bool, size: Option<(u16, u16)>) -> impl Future<Output = Option<super::Spot>> + Send + 'static {
    let spot = strip::ghost(&label, local, size);
    async move {
        match spot.await {
            Ok(Some(spot)) if spot.at == "app" && spot.id != 0 => {
                let shows = super::Aim::shown_by(&spot.title);
                Some(super::Spot::App(super::Aim { window: spot.id, x: 0, y: 0, since: std::time::Instant::now(), local, shows }))
            }
            Ok(Some(spot)) => Some(super::Spot::Folder(crate::appwindow::linux::folder(spot).await)),
            _ => None,
        }
    }
}

pub fn preview(picture: crate::preview::Preview) {
    strip::preview(&crate::preview::base64(&picture.png()));
}

pub fn land() {
    strip::land();
}

/// A próxima referência é um regresso: a porta mostra-o de outra maneira.
pub fn returning() {
    strip::returning();
}

pub fn unghost() {
    strip::unghost();
}

pub fn show(zone: Zone) -> impl Future<Output = Given> + Send + 'static {
    let mut program = Command::new(PYTHON);
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    program.env("BINDNET_STRIP", &zone.text).env("BINDNET_STRIP_SIDE", zone.side.name());
    program.env("BINDNET_STRIP_ACCEPTS", if zone.accepts { "1" } else { "0" });
    program.env("BINDNET_STRIP_CARRIES", if zone.carries { "1" } else { "0" });
    program.env("BINDNET_STRIP_TAKE", if zone.take { "1" } else { "0" });
    let child = program.spawn();
    if let Ok(child) = &child
        && let Some(pid) = child.id()
    {
        strip::open(zone.side, pid);
    }
    async move {
        let ended = match child {
            Ok(child) => tokio::time::timeout(LONGEST, last_said(child)).await.ok().flatten(),
            Err(_) => None,
        };
        strip::close();
        match ended {
            Some(Said::Drop(paths)) if !paths.is_empty() => Given::Drop(paths),
            Some(Said::Carry(paths)) if !paths.is_empty() => Given::Carry(paths),
            Some(Said::Caught(paths)) if !paths.is_empty() => Given::Caught(paths),
            Some(Said::Unused(_)) => Given::Unused,
            _ => Given::Nothing,
        }
    }
}

/// O que a faixa disse por fim; a meio pode pedir o Escape que cancela o arrasto.
async fn last_said(mut child: tokio::process::Child) -> Option<Said> {
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    let mut last = None;
    while let Ok(Some(line)) = lines.next_line().await {
        match serde_json::from_str(&line) {
            Ok(Said::Escape(_)) => cancel_drag(),
            said => last = said.ok(),
        }
    }
    let _ = child.wait().await;
    last
}
