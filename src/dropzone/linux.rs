//! No GNOME: a extensão diz se há um botão premido quando o rato bate na borda e põe lá a faixa,
//! que é uma janela GTK 4 (só ela recebe um arrasto de ficheiros no Wayland).
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::Zone;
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

pub fn show(zone: Zone) -> impl Future<Output = Vec<PathBuf>> + Send + 'static {
    let mut program = Command::new(PYTHON);
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    program.env("BINDNET_STRIP", &zone.text).env("BINDNET_STRIP_SIDE", zone.side.name());
    program.env("BINDNET_STRIP_ACCEPTS", if zone.accepts { "1" } else { "0" });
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
        ended.and_then(|out| serde_json::from_slice(&out.stdout).ok()).unwrap_or_default()
    }
}
