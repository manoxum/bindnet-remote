//! O ecrã de um celular pelo cabo, com o codificador do nosso app. Ao contrário do `screenrecord`,
//! diz onde acaba cada imagem: mostra-se logo, sem esperar pela seguinte.
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::{Instant, timeout};

use super::{Media, Output};
use crate::phone::adb;
use crate::wire::messages::ViewRequest;

const MAGIC: &[u8; 4] = b"BNV1";
/// Lançar o Android por adb e abrir o codificador.
const PATIENCE: Duration = Duration::from_secs(5);
/// Nenhuma imagem chega perto disto: mais é lixo.
const LARGEST: usize = 16 << 20;

/// Acaba quando o celular deixa de enviar. `false` se nunca mostrou nada: app antigo, ou um Android
/// que não o deixa.
pub async fn session(serial: &str, request: ViewRequest, rate: &str, output: &Output, started: Instant) -> Result<bool> {
    // Só números entram no comando.
    let (longest, fps) = (request.width.clamp(320, 1920), request.fps.clamp(5, 60));
    let line = format!(
        "p=$(pm path com.bindnet.node | head -n 1); CLASSPATH=${{p#package:}} exec app_process /system/bin com.bindnet.node.share.cable.CableRecorder {longest} {fps} {rate} 2>/dev/null"
    );
    let mut recorder = adb::on(serial, &["exec-out", &line]).spawn()?;
    let mut video = recorder.stdout.take().context("sem saída")?;
    let mut shown = false;
    let first = async {
        let mut magic = [0; 4];
        video.read_exact(&mut magic).await?;
        ensure!(&magic == MAGIC, "não é o nosso gravador");
        read(&mut video, started).await
    };
    let Ok(Ok(first)) = timeout(PATIENCE, first).await else { return Ok(false) };
    output.send(first)?;
    while let Ok(media) = read(&mut video, started).await {
        shown |= matches!(media, Media::Video { .. });
        output.send(media)?;
    }
    Ok(shown)
}

/// Um pedaço: o que é, quando (relógio do celular), quanto mede e o conteúdo.
async fn read(video: &mut (impl AsyncRead + Unpin), started: Instant) -> Result<Media> {
    let kind = video.read_u8().await?;
    let _ = video.read_u64().await?;
    let size = video.read_u32().await? as usize;
    ensure!(size <= LARGEST, "pedaço grande demais");
    let mut data = vec![0; size];
    video.read_exact(&mut data).await?;
    Ok(match (kind, &data[..]) {
        (0 | 1, _) => Media::Video { key: kind == 1, micros: started.elapsed().as_micros() as u64, data: Arc::new(data) },
        (2, &[a, b, c, d, e, f, g, h]) => Media::Info { width: u32::from_be_bytes([a, b, c, d]), height: u32::from_be_bytes([e, f, g, h]) },
        _ => bail!("pedaço desconhecido"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os mesmos bytes que o app escreve no ensaio dele (`CablePipeTest`).
    #[tokio::test]
    async fn reads_what_the_phone_writes() {
        let mut bytes: &[u8] = &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3, 0x60, 0, 0, 7, 0x80, 1, 0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 3, 7, 8, 9];
        let now = Instant::now();
        assert!(matches!(read(&mut bytes, now).await, Ok(Media::Info { width: 864, height: 1920 })));
        let Ok(Media::Video { key: true, data, .. }) = read(&mut bytes, now).await else { panic!("falta a imagem") };
        assert_eq!(*data, [7, 8, 9]);
        assert!(read(&mut bytes, now).await.is_err(), "acabou");
        let mut wrong: &[u8] = &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(read(&mut wrong, now).await.is_err(), "não reserva memória para lixo");
    }
}
