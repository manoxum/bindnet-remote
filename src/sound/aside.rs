//! O som da placa «Bindnet» numa saída deste computador enquanto nenhum destino o puder tocar:
//! sem isto, quem a deixasse escolhida ficava sem som nenhum.
use std::path::PathBuf;

use super::group::{NAME, plain, program, run};

/// Toca em `output` até o futuro ser largado. A placa fica como está: nada se interrompe.
pub async fn aside(dir: PathBuf, output: String) {
    if let Some(output) = Some(&output).filter(plain) {
        run(dir.join("sound-aside.conf"), config(output)).await
    }
}

/// Passivo dos dois lados: em silêncio, as placas podem adormecer.
fn config(output: &str) -> String {
    program(&format!(
        r#"{{ name = libpipewire-module-loopback args = {{
    audio.position = [ FL FR ]
    capture.props = {{ node.name = "bindnet.aside.in" stream.capture.sink = true target.object = "{NAME}" node.passive = true node.dont-reconnect = true node.latency = 240/48000 }}
    playback.props = {{ node.name = "bindnet.aside.out" node.description = "Bindnet" target.object = "{output}" node.passive = true node.dont-reconnect = true node.latency = 240/48000 }}
  }} }}"#
    ))
}
