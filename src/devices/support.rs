//! O que este computador tem para mostrar a câmara e o micro, e o que lhe falta. Não carrega nem
//! instala nada, e não abre nenhum dispositivo.
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};

use serde::Serialize;

pub const NO_GSTREAMER: &str = "Falta o GStreamer (no Ubuntu: gstreamer1.0-tools, gstreamer1.0-pipewire e gstreamer1.0-plugins-good).";
pub const NO_DECODER: &str = "Falta um descodificador H.264 (no Ubuntu: gstreamer1.0-libav).";
#[cfg(target_os = "linux")]
pub const NO_PIPEWIRE: &str = "Falta o PipeWire (no Ubuntu: pipewire-bin).";
const ONLY_SOME: &str = "A câmara aparece nos programas que usam o PipeWire (navegadores e OBS recentes). Para aparecer em todos, falta o módulo v4l2loopback \
     com um dispositivo chamado «Bindnet»; instalá-lo e carregá-lo pede a senha de administrador.";
const ELSEWHERE: &str = "Por agora, a câmara e o microfone do celular só aparecem em computadores com Linux.";

/// Por ordem: o primeiro não guarda imagens; com fios por imagem (o normal), atrasava 350 ms.
const DECODERS: [&str; 2] = ["avdec_h264 thread-type=slice max-threads=4", "openh264dec"];

/// Como um aparelho aparece neste computador.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Way {
    /// `v4l2` (todos os programas), `pipewire` ou vazio (não dá).
    pub method: &'static str,
    /// O que falta, para mostrar a quem usa; com `method`, é só um aviso.
    pub problem: &'static str,
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Support {
    pub camera: Way,
    pub microphone: Way,
}

/// Vê o que há; demora (pergunta ao GStreamer), por isso corre à parte.
pub fn look() -> Support {
    if !cfg!(target_os = "linux") {
        let way = Way { method: "", problem: ELSEWHERE };
        return Support { camera: way.clone(), microphone: way };
    }
    let missing = |problem| Way { method: "", problem };
    let looped = !devices(Path::new(DEVICES)).is_empty();
    let decodes = decoder().is_some();
    Support {
        camera: match (has("gdpdepay"), decodes, looped && has("v4l2sink"), has("pipewiresink")) {
            (false, ..) => missing(NO_GSTREAMER),
            (_, false, ..) => missing(NO_DECODER),
            (_, _, true, _) => Way { method: "v4l2", problem: "" },
            (.., true) => Way { method: "pipewire", problem: ONLY_SOME },
            _ => missing(NO_GSTREAMER),
        },
        microphone: match (has("gdpdepay") && has("opusdec"), runs("pw-play", "--version")) {
            (false, _) => missing(NO_GSTREAMER),
            #[cfg(target_os = "linux")]
            (_, false) => missing(NO_PIPEWIRE),
            _ => Way { method: "pipewire", problem: "" },
        },
    }
}

/// O descodificador a usar, com as opções dele.
pub fn decoder() -> Option<&'static str> {
    DECODERS.into_iter().find(|line| line.split(' ').next().is_some_and(has))
}

fn has(element: &str) -> bool {
    runs("gst-inspect-1.0", &format!("--exists {element}"))
}

fn runs(program: &str, arguments: &str) -> bool {
    let done = Command::new(program).args(arguments.split(' ')).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    done.is_ok_and(|status| status.success())
}

const DEVICES: &str = "/sys/devices/virtual/video4linux";

/// Um dispositivo v4l2loopback do Bindnet; cada um serve uma câmara de cada vez.
pub struct Loopback {
    pub path: String,
}

static TAKEN: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

/// Reserva um que esteja livre.
pub fn loopback() -> Option<Loopback> {
    let mut taken = TAKEN.lock().unwrap();
    let path = devices(Path::new(DEVICES)).into_iter().find(|path| !taken.contains(path)).filter(|_| has("v4l2sink"))?;
    taken.insert(path.clone());
    Some(Loopback { path })
}

impl Drop for Loopback {
    fn drop(&mut self) {
        TAKEN.lock().unwrap().remove(&self.path);
    }
}

/// Só os que têm o nome do Bindnet: os outros são de quem os criou.
fn devices(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else { return vec![] };
    let mut found: Vec<String> = entries
        .flatten()
        .filter(|entry| std::fs::read_to_string(entry.path().join("name")).is_ok_and(|name| name.contains("Bindnet")))
        .map(|entry| format!("/dev/{}", entry.file_name().to_string_lossy()))
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_loopback_is_used() {
        let root = std::env::temp_dir().join(format!("bindnet-loopback-{}", std::process::id()));
        for (name, title) in [("video7", "OBS Virtual Camera"), ("video9", "Celular (Bindnet)\n"), ("video8", "Bindnet")] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("name"), title).unwrap();
        }
        let found = devices(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, ["/dev/video8", "/dev/video9"]);
        assert!(devices(&root).is_empty(), "sem o módulo");
    }
}
