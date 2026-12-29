//! No GNOME: a extensão diz se há um botão premido quando o rato bate na borda e põe lá a faixa,
//! que é uma janela GTK 4 (só ela recebe um arrasto de ficheiros no Wayland).
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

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
}

pub fn show(zone: Zone) -> impl Future<Output = Given> + Send + 'static {
    let mut program = Command::new(PYTHON);
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    program.env("BINDNET_STRIP", &zone.text).env("BINDNET_STRIP_SIDE", zone.side.name());
    program.env("BINDNET_STRIP_ACCEPTS", if zone.accepts { "1" } else { "0" });
    program.env("BINDNET_STRIP_CARRIES", if zone.carries { "1" } else { "0" });
    let child = program.spawn();
    if let Ok(child) = &child
        && let Some(pid) = child.id()
    {
        strip::open(zone.side, pid);
    }
    async move {
        let ended = match child {
            Ok(child) => tokio::time::timeout(LONGEST, child.wait_with_output()).await.ok().and_then(Result::ok),
            Err(_) => None,
        };
        strip::close();
        match ended.and_then(|out| serde_json::from_slice(&out.stdout).ok()) {
            Some(Said::Drop(paths)) if !paths.is_empty() => Given::Drop(paths),
            Some(Said::Carry(paths)) if !paths.is_empty() => Given::Carry(paths),
            Some(Said::Unused(_)) => Given::Unused,
            _ => Given::Nothing,
        }
    }
}
