//! O GStreamer deste computador: onde está, e o que lhe falta quando não arranca.
use std::path::PathBuf;

use tokio::process::Command;

use crate::phone::adb::command;

#[cfg(windows)]
pub const MISSING: &str = "instale o GStreamer (gstreamer.freedesktop.org, versão de 64 bits, instalação completa) e volte a abrir o Bindnet";
#[cfg(not(windows))]
pub const MISSING: &str = "instale o GStreamer (no Ubuntu: gstreamer1.0-tools, gstreamer1.0-pipewire e gstreamer1.0-plugins-ugly)";

/// O instalador do Windows não junta o GStreamer aos programas que qualquer um encontra: diz só
/// em que pasta ficou, numa variável do sistema.
#[cfg(windows)]
fn program(name: &str) -> PathBuf {
    let told = ["GSTREAMER_1_0_ROOT_MSVC_X86_64", "GSTREAMER_1_0_ROOT_MINGW_X86_64", "GSTREAMER_1_0_ROOT_X86_64"].into_iter().filter_map(std::env::var_os);
    let usual = [r"C:\Program Files\gstreamer\1.0\msvc_x86_64", r"C:\gstreamer\1.0\msvc_x86_64", r"C:\gstreamer\1.0\mingw_x86_64"];
    let folders = told.map(PathBuf::from).chain(usual.map(PathBuf::from));
    folders.map(|folder| folder.join("bin").join(format!("{name}.exe"))).find(|path| path.exists()).unwrap_or_else(|| name.into())
}

#[cfg(not(windows))]
fn program(name: &str) -> PathBuf {
    name.into()
}

pub fn launch(line: &str) -> Command {
    let mut gst = command(program("gst-launch-1.0"));
    gst.arg("-q").args(line.split_whitespace());
    gst
}

/// O elemento está instalado? Falha se nem o GStreamer está.
pub async fn has(element: &str) -> std::io::Result<bool> {
    Ok(command(program("gst-inspect-1.0")).arg("--exists").arg(element).status().await?.success())
}

/// Os elementos de uma linha; o que tem `/` ou `,` descreve o formato entre dois deles.
fn elements(line: &str) -> impl Iterator<Item = &str> {
    line.split(" ! ").filter_map(|part| part.split_whitespace().next()).filter(|name| !name.contains(['/', ',']))
}

/// Porque é que esta linha não correu, para a pessoa. Só se pergunta depois de falhar.
pub async fn explain(line: &str) -> String {
    let mut absent = vec![];
    for element in elements(line) {
        match has(element).await {
            Ok(true) => {}
            Ok(false) => absent.push(element),
            Err(_) => return MISSING.into(),
        }
    }
    match absent.is_empty() {
        true => "o GStreamer parou".into(),
        false => format!("falta ao GStreamer: {}; {MISSING}", absent.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_elements_of_a_line() {
        let line = "wasapi2src loopback=true ! queue leaky=downstream ! audio/x-raw,rate=48000 ! opusenc bitrate=1 ! fdsink fd=1";
        assert_eq!(elements(line).collect::<Vec<_>>(), ["wasapi2src", "queue", "opusenc", "fdsink"]);
    }
}
