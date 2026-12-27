use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::Mutex;

use anyhow::{Result, ensure};
use objc2_audio_toolbox::*;
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;

use super::blocks::{CHANNELS, MOST_FRAMES, duration};
use super::{converter::plain, opus::Decoder};
use crate::sound::player::QUIET;

/// Blocos de 5 ms na fila do sistema: é o atraso máximo, e o que não couber perde-se.
const POOL: usize = 8;
/// Blocos juntos antes de começar: a mesma reserva dos outros sistemas.
const RESERVE: usize = 6;

/// Os blocos que o sistema já tocou e se podem voltar a encher.
type Free = Mutex<Vec<AudioQueueBufferRef>>;

/// Uma fila de som do sistema, na saída que a pessoa tiver escolhida.
struct Speaker {
    queue: AudioQueueRef,
    /// Fora desta estrutura, para o endereço não mudar: o sistema guarda-o.
    free: Box<Free>,
    waiting: usize,
}

// SAFETY: as filas de som recebem chamadas de qualquer fio, e a lista tem tranca.
unsafe impl Send for Speaker {}

unsafe extern "C-unwind" fn played(free: *mut c_void, _: AudioQueueRef, buffer: AudioQueueBufferRef) {
    // SAFETY: é a lista de `Speaker`, que só sai depois de a fila acabar.
    unsafe { &*free.cast::<Free>() }.lock().unwrap().push(buffer);
}

impl Speaker {
    /// Com lugar para blocos de `frames` amostras por canal.
    fn new(frames: usize) -> Result<Speaker> {
        let (free, mut queue, mut format) = (Box::new(Free::default()), null_mut(), plain());
        let size = (frames.min(MOST_FRAMES) * CHANNELS * size_of::<f32>()) as u32;
        // SAFETY: o endereço da lista vale até `drop`, que acaba primeiro com a fila.
        unsafe {
            let status =
                AudioQueueNewOutput(NonNull::from(&mut format), Some(played), (&raw const *free).cast_mut().cast(), None, None, 0, NonNull::from(&mut queue));
            ensure!(status == 0 && !queue.is_null(), "o Mac não abriu a saída de som (erro {status})");
            let speaker = Speaker { queue, free, waiting: 0 };
            for _ in 0..POOL {
                let mut buffer = null_mut();
                ensure!(AudioQueueAllocateBuffer(queue, size, NonNull::from(&mut buffer)) == 0, "o Mac não deu memória para o som");
                speaker.free.lock().unwrap().push(buffer);
            }
            Ok(speaker)
        }
    }

    fn play(&mut self, sound: &[u8]) -> Result<()> {
        let Some(buffer) = self.free.lock().unwrap().pop() else { return Ok(()) };
        // SAFETY: o bloco é nosso até o entregarmos, e copia-se só o que lá cabe.
        unsafe {
            let size = sound.len().min((*buffer).mAudioDataBytesCapacity as usize);
            (*buffer).mAudioData.cast::<u8>().copy_from_nonoverlapping(NonNull::from(sound).cast(), size);
            (*buffer).mAudioDataByteSize = size as u32;
            ensure!(AudioQueueEnqueueBuffer(self.queue, buffer, 0, null()) == 0, "o Mac deixou de tocar o som");
            self.waiting += 1;
            if self.waiting == RESERVE {
                ensure!(AudioQueueStart(self.queue, null()) == 0, "o Mac não começou a tocar o som");
            }
        }
        Ok(())
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        // SAFETY: com `true` acaba já, e `played` não volta a ser chamada.
        unsafe { AudioQueueDispose(self.queue, true) };
    }
}

/// Toca o que chega (instante e um pacote de Opus) até haver silêncio.
pub async fn run(mut packets: Receiver<Vec<u8>>) -> Result<()> {
    let mut open: Option<(Decoder, Speaker)> = None;
    while let Ok(Some(data)) = timeout(QUIET, packets.recv()).await {
        let Some((packet, frames)) = data.get(8..).and_then(|packet| Some((packet, duration(packet)?))) else { continue };
        let (decoder, speaker) = match &mut open {
            Some(open) if open.0.frames == frames => open,
            other => other.insert((Decoder::new(frames)?, Speaker::new(frames)?)),
        };
        if let Some(sound) = decoder.decode(packet) {
            speaker.play(&sound)?;
        }
    }
    Ok(())
}
