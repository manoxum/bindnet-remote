use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::process::Child;

use super::gdp::{self, Parcel};
use super::pace::Pace;
use super::{KEY_SECONDS, Media, Output, gst};
use crate::input::{Extension, Host};
use crate::wire::messages::ViewRequest;

/// Abrir a sessão do sistema já autorizada demora menos do que isto.
const PATIENCE: Duration = Duration::from_secs(2);
const ASKING: &str = "O computador ainda não deu a permissão. Se lá aparecer um pedido para partilhar o ecrã, aceite-o.";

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

fn missing() -> String {
    format!("Para mostrar este ecrã {}", gst::MISSING)
}

async fn encoder(rate: u32, fps: u32) -> Result<String> {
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

/// Mostra este computador até o futuro ser largado, a `rate` kbit/s no máximo.
pub async fn share(host: Arc<Host>, request: ViewRequest, rate: u32, output: Output, pace: Arc<Pace>, extension: Option<&Arc<Extension>>) {
    if let Err(problem) = video(&host, request, rate, &output, &pace, extension).await {
        let _ = output.send(Media::Problem(format!("{problem:#}")));
    }
}

/// Diz a quem espera porque é que ainda não há imagem.
async fn waiting(output: &Output) {
    tokio::time::sleep(PATIENCE).await;
    let _ = output.send(Media::Problem(ASKING.into()));
    std::future::pending().await
}

async fn video(host: &Host, request: ViewRequest, rate: u32, output: &Output, pace: &Pace, extension: Option<&Arc<Extension>>) -> Result<()> {
    let (fps, width) = (request.fps.clamp(5, 60), request.width.clamp(320, 3840));
    let source = match extension {
        Some(extension) => extension.source(request.monitor().0, request.monitor().1).await?,
        None => tokio::select! {
            source = host.screen() => source?,
            _ = waiting(output) => return Ok(()),
        },
    };
    let height = width as f64 * source.height / source.width;
    let (width, height) = if f64::from(width) > source.width { (source.width, source.height) } else { (width.into(), height) };
    let (width, height) = (width as u32 & !1, height as u32 & !1);
    let encoder = encoder(rate.min(width * 11), fps).await?;
    let line = format!(
        "{} ! queue leaky=downstream max-size-buffers=1 ! videorate drop-only=true ! videoconvertscale ! video/x-raw,format=NV12,width={width},height={height},pixel-aspect-ratio=1/1 \
         ! {encoder} ! h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au ! gdppay ! fdsink fd=1",
        source.element
    );
    let mut child = launch(&line, source.keep)?;
    let mut out = child.stdout.take().context("sem saída")?;
    shorten(&out, rate as usize * 1000 / 8 / fps as usize);
    loop {
        // Primeiro o espaço: o que ficar no codificador ainda pode ser trocado por mais recente.
        pace.room().await;
        let parcel = match gdp::read(&mut out).await {
            Ok(parcel) => parcel,
            Err(_) => anyhow::bail!("a captura do ecrã parou: {}", gst::explain(&line).await),
        };
        match parcel {
            Parcel::Caps(caps) => {
                let size = |field, other| gdp::number(&caps, field).unwrap_or(other);
                output.send(Media::Info { width: size("width", width), height: size("height", height) })?;
            }
            Parcel::Unit(unit) => {
                pace.handed();
                output.send(Media::Video { key: unit.key, micros: unit.micros, data: Arc::new(unit.data) })?;
            }
        }
    }
}

/// O tubo do sistema leva 64 KiB: num débito baixo eram várias imagens já velhas à espera.
#[cfg(target_os = "linux")]
fn shorten(out: &tokio::process::ChildStdout, bytes: usize) {
    use std::os::fd::AsRawFd;
    let size = bytes.next_power_of_two().clamp(4 << 10, 64 << 10);
    // Se o sistema recusar, fica como estava.
    unsafe { libc::fcntl(out.as_raw_fd(), libc::F_SETPIPE_SZ, size as libc::c_int) };
}

#[cfg(not(target_os = "linux"))]
fn shorten(_: &tokio::process::ChildStdout, _: usize) {}

pub fn launch(line: &str, keep: crate::input::Keep) -> Result<Child> {
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut gst = gst::launch(line);
    #[cfg(target_os = "linux")]
    if let Some(fd) = keep {
        use std::os::fd::AsRawFd;
        // O filho recebe a ligação ao PipeWire no descritor 3.
        unsafe {
            gst.pre_exec(move || {
                let copied = if fd.as_raw_fd() == 3 { libc::fcntl(3, libc::F_SETFD, 0) } else { libc::dup2(fd.as_raw_fd(), 3) };
                if copied < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = keep;
    gst.spawn().with_context(missing)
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
