//! A captura em «loopback»: o que sai pelas colunas, lido antes de lá chegar.
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::error::TrySendError;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};

use super::opus::Encoder;
use crate::sound::mac::blocks::{Blocks, CHANNELS, RATE};
use crate::wire::frames;

/// Espaço do sistema, em décimos de microssegundo, e de quanto em quanto se vai buscar o som.
const BUFFER: i64 = 1_000_000;
const LOOK: Duration = Duration::from_millis(3);
const FLOAT: u16 = 3;

/// Corre até já ninguém ouvir ou a saída de som mudar.
pub fn run(feed: &Sender<Vec<u8>>) -> Result<()> {
    // SAFETY: par com o `CoUninitialize` no fim do fio.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let done = capture(feed);
    // SAFETY: tudo o que usava o COM já foi largado ao sair de `capture`.
    unsafe { CoUninitialize() };
    done
}

/// O som de saída, sempre em 48 kHz estéreo: o sistema converte o que for preciso.
fn open() -> Result<(IAudioClient, IAudioCaptureClient)> {
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: (RATE * CHANNELS * 4) as u32,
        nBlockAlign: (CHANNELS * 4) as u16,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: interfaces do sistema, usadas pela ordem que o WASAPI documenta.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole).context("este computador não tem saída de som")?;
        let client: IAudioClient = speakers.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None).context("o Windows não deixou captar o som")?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok((client, capture))
    }
}

fn capture(feed: &Sender<Vec<u8>>) -> Result<()> {
    let (_client, capture) = open()?;
    let (mut blocks, mut encoder, start) = (Blocks::default(), Encoder::new()?, Instant::now());
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut gone = false;
    while !gone && !feed.is_closed() {
        // SAFETY: o bloco lê-se entre `GetBuffer` e `ReleaseBuffer`, com o tamanho que o sistema diz.
        unsafe {
            while capture.GetNextPacketSize().context("a saída de som mudou")? > 0 {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                left.clear();
                right.clear();
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    left.resize(count as usize, 0.0);
                    right.resize(count as usize, 0.0);
                } else {
                    for index in 0..count as usize * CHANNELS {
                        let sample = data.cast::<f32>().add(index).read_unaligned();
                        if index % CHANNELS == 0 { left.push(sample) } else { right.push(sample) }
                    }
                }
                capture.ReleaseBuffer(count)?;
                let micros = (start.elapsed().as_micros() as u64).saturating_sub(u64::from(count) * 1_000_000 / RATE as u64);
                blocks.push(micros, &left, &right, |at, block| {
                    if let Some(packet) = encoder.encode(block) {
                        gone |= matches!(feed.try_send(frames::audio(at, &packet)), Err(TrySendError::Closed(_)));
                    }
                });
            }
        }
        thread::sleep(LOOK);
    }
    Ok(())
}
