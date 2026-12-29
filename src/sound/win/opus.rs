//! Opus como nos outros sistemas: 48 kHz, estéreo, 128 kbit/s e o modo de menor atraso.
use anyhow::{Result, ensure};
use unsafe_libopus::*;

use crate::sound::mac::blocks::{CHANNELS, RATE};

/// Maior pacote de Opus possível.
const MAX_PACKET: usize = 1275;
const BITRATE: i32 = 128_000;

pub struct Encoder(*mut OpusEncoder);

impl Encoder {
    pub fn new() -> Result<Encoder> {
        let mut error = 0;
        // SAFETY: valores aceites pelo Opus e um ponteiro de saída local.
        unsafe {
            let state = opus_encoder_create(RATE as i32, CHANNELS as i32, OPUS_APPLICATION_RESTRICTED_LOWDELAY, &mut error);
            ensure!(!state.is_null() && error == 0, "o Opus não arrancou (erro {error})");
            opus_encoder_ctl!(state, OPUS_SET_BITRATE_REQUEST, BITRATE);
            Ok(Encoder(state))
        }
    }

    /// Um bloco de 5 ms com os canais intercalados.
    pub fn encode(&mut self, block: &[f32]) -> Option<Vec<u8>> {
        let mut packet = vec![0; MAX_PACKET];
        // SAFETY: o bloco tem as amostras ditas e o pacote o tamanho dito.
        let size = unsafe { opus_encode_float(self.0, block.as_ptr(), (block.len() / CHANNELS) as i32, packet.as_mut_ptr(), MAX_PACKET as i32) };
        packet.truncate(usize::try_from(size).ok().filter(|&size| size > 0)?);
        Some(packet)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: criado em `new` e largado uma só vez.
        unsafe { opus_encoder_destroy(self.0) }
    }
}
