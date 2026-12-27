use std::sync::Arc;

use anyhow::{Result, bail};
use objc2_core_media::CMTime;
use objc2_core_video::kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
use objc2_screen_capture_kit::{SCStreamConfiguration, SCStreamOutputType};
use tokio::sync::mpsc::unbounded_channel;

use super::super::{Media, Output};
use super::capture::{self, Taken};
use super::encoder::Encoder;
use super::size::fit;
use crate::input::mac::{displays, permit};
use crate::input::{Extension, Host};
use crate::wire::messages::ViewRequest;

/// Imagens que o sistema pode ter em mãos: menos do que três e ele começa a saltá-las.
const DEPTH: isize = 3;

/// Mostra este Mac até o futuro ser largado, a `rate` kbit/s no máximo.
pub async fn share(_: Arc<Host>, request: ViewRequest, rate: u32, output: Output, _: Option<&Arc<Extension>>) {
    if let Err(problem) = video(request, rate, &output).await {
        let _ = output.send(Media::Problem(format!("{problem:#}")));
    }
}

async fn video(request: ViewRequest, rate: u32, output: &Output) -> Result<()> {
    if !permit::screen() {
        permit::ask_screen();
        bail!(permit::NO_SCREEN);
    }
    let fps = request.fps.clamp(5, 60);
    let (width, height) = fit(request.width, displays::pixels(displays::main().0));
    let encoder = Encoder::new((width, height), fps, rate.min(width * 11), output.clone())?;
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
        Taken::Sample(sample) => encoder.encode(sample),
        Taken::Stopped(why) => drop(stop.send(why)),
    })
    .await?;
    let why = stopped.recv().await.unwrap_or_default();
    bail!("a captura do ecrã parou: {why}")
}
