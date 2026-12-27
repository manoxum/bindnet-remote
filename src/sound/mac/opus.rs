//! Opus nos dois sentidos, pelo conversor de som do sistema.
use std::ptr::NonNull;

use anyhow::Result;
use objc2_audio_toolbox::{AudioConverterSetProperty, kAudioConverterEncodeBitRate};
use objc2_core_audio_types::AudioStreamPacketDescription;

use super::blocks::{CHANNELS, FRAMES, MOST_FRAMES};
use super::converter::{Converter, Feed, SAMPLE, opus, plain};

/// Maior pacote de Opus possível.
const MAX_PACKET: usize = 1275;
const BITRATE: u32 = 128_000;

fn bytes(samples: &[f32]) -> &[u8] {
    // SAFETY: qualquer `f32` se pode ler como bytes, e o tamanho é o mesmo.
    unsafe { std::slice::from_raw_parts(samples.as_ptr().cast(), size_of_val(samples)) }
}

pub struct Encoder(Converter);

impl Encoder {
    pub fn new() -> Result<Encoder> {
        let converter = Converter::new(plain(), opus(FRAMES))?;
        let mut rate = BITRATE;
        // SAFETY: a propriedade é um `u32`. Se o Mac a recusar, fica o débito dele.
        unsafe { AudioConverterSetProperty(converter.0, kAudioConverterEncodeBitRate, size_of::<u32>() as u32, NonNull::from(&mut rate).cast()) };
        Ok(Encoder(converter))
    }

    /// Um bloco de 5 ms; `None` enquanto o Opus ainda está a encher.
    pub fn encode(&mut self, block: &[f32]) -> Option<Vec<u8>> {
        let mut packet = vec![0; MAX_PACKET];
        let feed = Feed { data: bytes(block), packets: (block.len() / CHANNELS) as u32, description: described(0) };
        let (_, size) = self.0.turn(feed, &mut packet, 1)?;
        packet.truncate(size);
        Some(packet)
    }
}

pub struct Decoder {
    converter: Converter,
    pub frames: usize,
}

impl Decoder {
    /// Para pacotes com `frames` amostras por canal.
    pub fn new(frames: usize) -> Result<Decoder> {
        Ok(Decoder { converter: Converter::new(opus(frames), plain())?, frames })
    }

    pub fn decode(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let mut out = vec![0; MOST_FRAMES.min(self.frames) * CHANNELS * SAMPLE];
        let feed = Feed { data: packet, packets: 1, description: described(packet.len()) };
        let (_, size) = self.converter.turn(feed, &mut out, self.frames as u32)?;
        out.truncate(size);
        Some(out)
    }
}

fn described(size: usize) -> AudioStreamPacketDescription {
    AudioStreamPacketDescription { mStartOffset: 0, mVariableFramesInPacket: 0, mDataByteSize: size as u32 }
}
