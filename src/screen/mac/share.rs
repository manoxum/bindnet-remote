use std::sync::Arc;

use anyhow::{Result, bail};
use objc2_core_foundation::{CFRetained, Type};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
use objc2_screen_capture_kit::{SCStreamConfiguration, SCStreamOutputType};
use tokio::sync::mpsc::unbounded_channel;

use super::super::{Media, Output, pace::Pace};
use super::capture::{self, Taken};
use super::encoder::Encoder;
use crate::screen::size::fit;
use super::turn::Turn;
use crate::input::mac::{displays, permit};
use crate::input::{Extension, Host};
use crate::wire::messages::ViewRequest;

/// Imagens que o sistema pode ter em mãos: menos do que três e ele começa a saltá-las. A outra é
/// a que aqui espera pela vez.
const DEPTH: isize = 4;

/// Uma imagem por codificar.
struct Picture(CFRetained<CMSampleBuffer>);

// SAFETY: o sistema já não lhe mexe depois de a entregar, e aqui só se lê.
unsafe impl Send for Picture {}

/// Mostra este Mac até o futuro ser largado, a `rate` kbit/s no máximo.
pub async fn share(_: Arc<Host>, request: ViewRequest, rate: u32, output: Output, pace: Arc<Pace>, _: Option<&Arc<Extension>>) {
    if let Err(problem) = video(request, rate, &output, pace).await {
        let _ = output.send(Media::Problem(format!("{problem:#}")));
    }
}

async fn video(request: ViewRequest, rate: u32, output: &Output, pace: Arc<Pace>) -> Result<()> {
    if !permit::screen() {
        permit::ask_screen();
        bail!(permit::NO_SCREEN);
    }
    let fps = request.fps.clamp(5, 60);
    let (width, height) = fit(request.width, displays::pixels(displays::main().0));
    let encoder = Arc::new(Encoder::new((width, height), fps, rate.min(width * 11), output.clone(), pace.clone())?);
    let turn = Arc::new(Turn::default());
    let theirs = (turn.clone(), pace.clone(), encoder.clone());
    let (stop, mut stopped) = unbounded_channel();
    output.send(Media::Info { width, height })?;
    let settings = move || {
        // SAFETY: valores dentro do que o ScreenCaptureKit aceita.
        unsafe {
            let settings = SCStreamConfiguration::new();
            settings.setWidth(width as usize);
            settings.setHeight(height as usize);
            settings.setMinimumFrameInterval(CMTime::new(1, fps as i32));
            settings.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
            settings.setShowsCursor(true);
            settings.setQueueDepth(DEPTH);
            settings
        }
    };
    let _capture = capture::start(SCStreamOutputType::Screen, settings, move |taken| match taken {
        // SAFETY: a imagem é um objeto válido, e fica com uma referência nossa.
        Taken::Sample(sample) if unsafe { sample.image_buffer() }.is_some() => {
            if let Some(sample) = theirs.0.offer(Picture(sample.retain())) {
                theirs.1.handed();
                theirs.2.encode(&sample.0);
                theirs.0.taken();
            }
        }
        // O ecrã não mudou.
        Taken::Sample(_) => {}
        Taken::Stopped(why) => drop(stop.send(why)),
    })
    .await?;
    // Só se codifica quando a rede tem espaço; até lá fica à espera a imagem mais recente.
    let keep_pace = async {
        loop {
            pace.room().await;
            match turn.open() {
                Some(sample) => {
                    pace.handed();
                    encoder.encode(&sample.0);
                }
                None => turn.used().await,
            }
        }
    };
    let why = tokio::select! {
        why = stopped.recv() => why.unwrap_or_default(),
        _ = keep_pace => unreachable!("o compasso não acaba"),
    };
    bail!("a captura do ecrã parou: {why}")
}
