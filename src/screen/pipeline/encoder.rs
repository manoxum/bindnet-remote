//! Que codificador há neste computador e como se lhe pede pouco atraso.
use anyhow::{Context, Result};

use crate::screen::{KEY_SECONDS, gst};

/// Codificadores por ordem de preferência, sempre sem imagens guardadas à espera.
const ENCODERS: [(&str, &str); 5] = [
    ("vah264enc", "rate-control=cbr bitrate={rate} key-int-max={gop} b-frames=0 ref-frames=1 target-usage=7"),
    // Há placas Intel que só têm este.
    ("vah264lpenc", "rate-control=cbr bitrate={rate} key-int-max={gop} b-frames=0 ref-frames=1 target-usage=7"),
    ("mfh264enc", "low-latency=true bitrate={rate} gop-size={gop} rc-mode=cbr"),
    ("x264enc", "tune=zerolatency speed-preset=superfast bitrate={rate} vbv-buf-capacity=200 key-int-max={gop} threads=4"),
    ("openh264enc", "usage-type=screen rate-control=bitrate bitrate={rate}000 gop-size={gop} complexity=low"),
];

/// Os da placa recusam um intervalo maior entre imagens-chave, e sem ele faziam uma por segundo.
const LONGEST_ON_CARD: u32 = 1024;

fn longest(name: &str, fps: u32) -> u32 {
    let wanted = fps * KEY_SECONDS;
    if name.starts_with("va") { wanted.min(LONGEST_ON_CARD) } else { wanted }
}

pub(super) fn missing() -> String {
    format!("Para mostrar este ecrã {}", gst::MISSING)
}

pub(super) async fn encoder(rate: u32, fps: u32) -> Result<String> {
    for (name, options) in ENCODERS {
        if gst::has(name).await.with_context(missing)? {
            // Poucas imagens-chave: cada uma gasta o débito de várias e nota-se. Uma falha não
            // espera por elas, porque a imagem recomeça.
            let options = options.replace("{rate}", &rate.to_string()).replace("{gop}", &longest(name, fps).to_string());
            return Ok(format!("{name} {options}"));
        }
    }
    anyhow::bail!("{}: falta um codificador H.264", missing())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_gets_an_interval_it_accepts() {
        assert_eq!((longest("vah264enc", 60), longest("vah264lpenc", 60), longest("x264enc", 60)), (1024, 1024, 7200));
        assert_eq!(longest("vah264enc", 5), 600);
    }
}
