//! O som do outro computador: Opus para a saída deste, com pouca folga. Atrasado, salta para o presente.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use unsafe_libopus::{OpusDecoder, opus_decode_float, opus_decoder_create, opus_decoder_destroy};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

use crate::screen::win::device::Runtime;
use crate::sound::mac::blocks::{CHANNELS, MOST_FRAMES, RATE};

const BUFFER: i64 = 1_000_000;
const FLOAT: u16 = 3;
/// Amostras de folga ao começar (20 ms) e o máximo à espera (60 ms).
const CUSHION: u32 = RATE as u32 / 50;
const MOST: u32 = RATE as u32 * 3 / 50;
/// Sem saída de som, volta-se a tentar passado isto.
const REST: Duration = Duration::from_secs(5);

/// Calado na doca: o som continua a chegar, para voltar no instante.
pub static MUTED: AtomicBool = AtomicBool::new(false);

/// Toca os pacotes que chegam até a leitura acabar.
pub fn run(packets: Receiver<Vec<u8>>) {
    let Ok(_runtime) = Runtime::start() else { return };
    loop {
        match play(&packets) {
            Ok(()) => return,
            Err(problem) => eprintln!("visor: sem som: {problem:#}"),
        }
        // Entretanto deita-se fora o que chega, para recomeçar no presente.
        let until = Instant::now() + REST;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if let Err(RecvTimeoutError::Disconnected) = packets.recv_timeout(left) {
                return;
            }
        }
    }
}

struct Decoder(*mut OpusDecoder);

impl Decoder {
    fn new() -> Result<Decoder> {
        let mut error = 0;
        // SAFETY: valores aceites pelo Opus e um ponteiro de saída local.
        let state = unsafe { opus_decoder_create(RATE as i32, CHANNELS as i32, &mut error) };
        ensure!(!state.is_null() && error == 0, "o Opus não arrancou (erro {error})");
        Ok(Decoder(state))
    }

    /// As amostras por canal que o pacote deu, em `room`.
    fn decode(&mut self, packet: &[u8], room: &mut [f32]) -> usize {
        // SAFETY: `room` leva o maior pacote possível e o tamanho dito é o dele.
        let count = unsafe { opus_decode_float(&mut *self.0, packet.as_ptr(), packet.len() as i32, room.as_mut_ptr(), MOST_FRAMES as i32, 0) };
        usize::try_from(count).unwrap_or(0)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: criado em `new` e largado uma só vez.
        unsafe { opus_decoder_destroy(self.0) }
    }
}

fn open() -> Result<(IAudioClient, IAudioRenderClient, u32)> {
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: (RATE * CHANNELS * 4) as u32,
        nBlockAlign: (CHANNELS * 4) as u16,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: interfaces do sistema, usadas pela ordem que o WASAPI documenta.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole).context("este computador não tem saída de som")?;
        let client: IAudioClient = speakers.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None).context("o Windows não abriu a saída de som")?;
        let render: IAudioRenderClient = client.GetService()?;
        let room = client.GetBufferSize()?;
        client.Start()?;
        Ok((client, render, room))
    }
}

/// Cada pacote traz o instante (8 octetos) e o Opus. `Ok`: a leitura acabou.
fn play(packets: &Receiver<Vec<u8>>) -> Result<()> {
    let (client, render, room) = open()?;
    let (mut decoder, mut samples) = (Decoder::new()?, vec![0.0; MOST_FRAMES * CHANNELS]);
    while let Ok(packet) = packets.recv() {
        let Some(opus) = packet.get(8..).filter(|opus| !opus.is_empty()) else { continue };
        let count = decoder.decode(opus, &mut samples) as u32;
        if MUTED.load(Ordering::Relaxed) {
            continue;
        }
        // SAFETY: escreve-se só o espaço que o sistema acabou de dar.
        unsafe {
            let waiting = client.GetCurrentPadding().context("a saída de som mudou")?;
            if count == 0 || waiting > MOST || waiting + count + CUSHION > room {
                continue;
            }
            // Parado ou no fim: uma folga de silêncio, para o próximo atraso da rede não se ouvir.
            if waiting == 0 {
                render.GetBuffer(CUSHION)?;
                render.ReleaseBuffer(CUSHION, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            let into = render.GetBuffer(count)?.cast::<f32>();
            std::ptr::copy_nonoverlapping(samples.as_ptr(), into, count as usize * CHANNELS);
            render.ReleaseBuffer(count, 0)?;
        }
    }
    Ok(())
}
