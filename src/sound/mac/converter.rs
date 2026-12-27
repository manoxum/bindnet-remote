//! O conversor de som do sistema, que também sabe Opus: um bloco entra, um bloco sai.
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

use anyhow::{Result, ensure};
use objc2_audio_toolbox::*;
use objc2_core_audio_types::*;

use super::blocks::{CHANNELS, RATE};

/// Não há mais nada para dar agora: não é uma falha.
const EMPTY: i32 = 0x656D_7074;
pub const SAMPLE: usize = size_of::<f32>();

/// Som por comprimir: `f32` com os canais intercalados.
pub fn plain() -> AudioStreamBasicDescription {
    let frame = (SAMPLE * CHANNELS) as u32;
    AudioStreamBasicDescription {
        mSampleRate: RATE as f64,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: frame,
        mFramesPerPacket: 1,
        mBytesPerFrame: frame,
        mChannelsPerFrame: CHANNELS as u32,
        mBitsPerChannel: SAMPLE as u32 * 8,
        mReserved: 0,
    }
}

pub fn opus(frames: usize) -> AudioStreamBasicDescription {
    AudioStreamBasicDescription {
        mFormatID: kAudioFormatOpus,
        mFormatFlags: 0,
        mBytesPerPacket: 0,
        mFramesPerPacket: frames as u32,
        mBytesPerFrame: 0,
        mBitsPerChannel: 0,
        ..plain()
    }
}

/// O que o conversor vem buscar.
pub struct Feed<'a> {
    pub data: &'a [u8],
    pub packets: u32,
    pub description: AudioStreamPacketDescription,
}

pub struct Converter(pub AudioConverterRef);

// SAFETY: um conversor pode mudar de fio, desde que só um o use de cada vez: aqui pede `&mut`.
unsafe impl Send for Converter {}

impl Converter {
    pub fn new(mut from: AudioStreamBasicDescription, mut to: AudioStreamBasicDescription) -> Result<Converter> {
        let mut made = null_mut();
        // SAFETY: as três moradas são de variáveis vivas.
        let status = unsafe { AudioConverterNew(NonNull::from(&mut from), NonNull::from(&mut to), NonNull::from(&mut made)) };
        ensure!(status == 0 && !made.is_null(), "este Mac não sabe converter o som (erro {status})");
        Ok(Converter(made))
    }

    /// Devolve quantos pacotes e bytes saíram.
    pub fn turn(&mut self, mut feed: Feed, out: &mut [u8], mut packets: u32) -> Option<(u32, usize)> {
        let buffer = AudioBuffer { mNumberChannels: CHANNELS as u32, mDataByteSize: out.len() as u32, mData: out.as_mut_ptr().cast() };
        let mut list = AudioBufferList { mNumberBuffers: 1, mBuffers: [buffer] };
        let mut described = AudioStreamPacketDescription { mStartOffset: 0, mVariableFramesInPacket: 0, mDataByteSize: 0 };
        // SAFETY: `supply` só usa `feed` durante esta chamada, e o tamanho de `out` vai na lista.
        let status = unsafe {
            AudioConverterFillComplexBuffer(self.0, Some(supply), (&raw mut feed).cast(), NonNull::from(&mut packets), NonNull::from(&mut list), &mut described)
        };
        (packets > 0 && (status == 0 || status == EMPTY)).then_some((packets, list.mBuffers[0].mDataByteSize as usize))
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: criado por nós e largado uma só vez.
        unsafe { AudioConverterDispose(self.0) };
    }
}

unsafe extern "C-unwind" fn supply(
    _: AudioConverterRef,
    mut packets: NonNull<u32>,
    mut list: NonNull<AudioBufferList>,
    description: *mut *mut AudioStreamPacketDescription,
    feed: *mut c_void,
) -> i32 {
    // SAFETY: `feed` é o de `turn`, que está à espera, e os outros são do conversor.
    unsafe {
        let feed = &mut *feed.cast::<Feed>();
        *packets.as_mut() = std::mem::take(&mut feed.packets);
        if *packets.as_ref() == 0 {
            return EMPTY;
        }
        list.as_mut().mBuffers[0] =
            AudioBuffer { mNumberChannels: CHANNELS as u32, mDataByteSize: feed.data.len() as u32, mData: feed.data.as_ptr().cast_mut().cast() };
        if !description.is_null() {
            *description = &mut feed.description;
        }
    }
    0
}
