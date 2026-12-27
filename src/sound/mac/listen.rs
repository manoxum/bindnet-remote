use std::ptr::{NonNull, null_mut};
use std::sync::Mutex;

use anyhow::{Result, bail};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMBlockBuffer, CMSampleBuffer, CMTime};
use objc2_screen_capture_kit::{SCStreamConfiguration, SCStreamOutputType};
use tokio::sync::mpsc::{channel, unbounded_channel};

use super::blocks::{Blocks, CHANNELS, RATE};
use super::opus::Encoder;
use crate::link::{Session, Set};
use crate::screen::mac::capture::{self, Taken};
use crate::wire::frames;

/// Pacotes de 5 ms à espera de sair; o que não couber perde-se em vez de atrasar.
const WAITING: usize = 32;

/// Uma lista com lugar para os dois canais, que o sistema dá em separado.
#[repr(C)]
struct Planes {
    count: u32,
    buffers: [AudioBuffer; CHANNELS],
}

/// Envia o que toca neste Mac, menos o que ele está a tocar de outros nós: senão o som dava
/// voltas sem fim.
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    let (feed, mut packets) = channel(WAITING);
    let (stop, mut stopped) = unbounded_channel();
    let state = Mutex::new((Blocks::default(), Encoder::new()?));
    let settings = || {
        // SAFETY: valores dentro do que o ScreenCaptureKit aceita.
        unsafe {
            let settings = SCStreamConfiguration::new();
            settings.setCapturesAudio(true);
            settings.setExcludesCurrentProcessAudio(true);
            settings.setSampleRate(RATE as isize);
            settings.setChannelCount(CHANNELS as isize);
            // A imagem vem sempre com o som: a mais pequena e mais rara possível.
            settings.setWidth(2);
            settings.setHeight(2);
            settings.setMinimumFrameInterval(CMTime::new(1, 1));
            settings
        }
    };
    let _capture = capture::start(SCStreamOutputType::Audio, settings, move |taken| match taken {
        Taken::Sample(sample) => {
            let mut state = state.lock().unwrap();
            let (blocks, encoder) = &mut *state;
            planes(sample, |micros, left, right| {
                blocks.push(micros, left, right, |at, block| {
                    if let Some(packet) = encoder.encode(block) {
                        let _ = feed.try_send(frames::audio(at, &packet));
                    }
                });
            });
        }
        Taken::Stopped(why) => drop(stop.send(why)),
    })
    .await?;
    loop {
        tokio::select! {
            Some(packet) = packets.recv() => {
                if let Some(link) = links.of(session) {
                    link.send_media(kind, packet, crate::sound::BACKLOG);
                }
            }
            why = stopped.recv() => bail!("a captura do som parou: {}", why.unwrap_or_default()),
        }
    }
}

/// O instante e os dois canais de um bloco; num som mono são o mesmo.
fn planes(sample: &CMSampleBuffer, each: impl FnOnce(u64, &[f32], &[f32])) {
    let empty = AudioBuffer { mNumberChannels: 0, mDataByteSize: 0, mData: null_mut() };
    let mut list = Planes { count: 0, buffers: [empty; CHANNELS] };
    let mut block: *mut CMBlockBuffer = null_mut();
    // SAFETY: a lista tem o tamanho indicado; o som só se lê enquanto `_block`, que o guarda,
    // está vivo, e é `f32` porque é assim que o ScreenCaptureKit o dá.
    unsafe {
        let status = sample.audio_buffer_list_with_retained_block_buffer(
            null_mut(),
            (&raw mut list).cast::<AudioBufferList>(),
            size_of::<Planes>(),
            None,
            None,
            0,
            &mut block,
        );
        let Some(_block) = NonNull::new(block).map(|block| CFRetained::from_raw(block)) else { return };
        if status != 0 || list.count == 0 {
            return;
        }
        let plane = |buffer: &AudioBuffer| match NonNull::new(buffer.mData.cast::<f32>()) {
            Some(data) => std::slice::from_raw_parts(data.as_ptr(), buffer.mDataByteSize as usize / size_of::<f32>()),
            None => &[],
        };
        let left = plane(&list.buffers[0]);
        let right = if list.count > 1 { plane(&list.buffers[1]) } else { left };
        each((sample.presentation_time_stamp().seconds() * 1e6) as u64, left, right);
    }
}
