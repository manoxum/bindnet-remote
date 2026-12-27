use std::ptr::{NonNull, null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, ensure};
use block2::RcBlock;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained};
use objc2_core_media::{CMSampleBuffer, CMVideoFormatDescriptionGetH264ParameterSetAtIndex, kCMTimeInvalid, kCMVideoCodecType_H264};
use objc2_video_toolbox::{VTCompressionSession, VTEncodeInfoFlags, kVTVideoEncoderSpecification_EnableLowLatencyRateControl};

use super::super::{Media, Output, pace::Pace};
use super::{annexb, settings};

pub struct Encoder {
    session: CFRetained<VTCompressionSession>,
    output: Output,
    pace: Arc<Pace>,
    /// Já se disse que falhou: não se repete a cada imagem.
    failed: AtomicBool,
}

// SAFETY: a sessão do VideoToolbox pode ser usada de qualquer fio.
unsafe impl Send for Encoder {}
unsafe impl Sync for Encoder {}

fn create(width: u32, height: u32, low_latency: bool) -> Option<CFRetained<VTCompressionSession>> {
    let mut session = null_mut();
    // SAFETY: a chave leva um booleano, e a sessão criada vem já com uma referência nossa.
    unsafe {
        let choice = CFDictionary::from_slices(&[kVTVideoEncoderSpecification_EnableLowLatencyRateControl], &[CFBoolean::new(true)]);
        let choice = low_latency.then(|| choice.as_opaque());
        let status = VTCompressionSession::create(
            None,
            width as i32,
            height as i32,
            kCMVideoCodecType_H264,
            choice,
            None,
            None,
            None,
            null_mut(),
            NonNull::from(&mut session),
        );
        NonNull::new(session).filter(|_| status == 0).map(|session| CFRetained::from_raw(session))
    }
}

impl Encoder {
    pub fn new((width, height): (u32, u32), fps: u32, rate: u32, output: Output, pace: Arc<Pace>) -> Result<Encoder> {
        // Os Macs mais antigos com Intel não têm o modo de baixa latência.
        let session = create(width, height, true).or_else(|| create(width, height, false));
        ensure!(session.is_some(), "este Mac não conseguiu codificar a imagem");
        let encoder = Encoder { session: session.unwrap(), output, pace, failed: AtomicBool::new(false) };
        settings::apply(&encoder.session, fps, rate);
        Ok(encoder)
    }

    /// Codifica a imagem e envia-a assim que a placa a der. Sem imagem (o ecrã não mudou) não
    /// há nada a fazer.
    pub fn encode(&self, sample: &CMSampleBuffer) {
        let (output, pace) = (self.output.clone(), self.pace.clone());
        let done = RcBlock::new(move |status: i32, _: VTEncodeInfoFlags, coded: *mut CMSampleBuffer| {
            // SAFETY: nulo ou válido durante esta chamada.
            if let Some(coded) = unsafe { coded.as_ref() }.filter(|_| status == 0)
                && let Some(media) = media(coded)
            {
                let _ = output.send(media);
            } else {
                // Não deu imagem: a seguinte não pode ficar à espera desta.
                pace.queued();
            }
        });
        // SAFETY: a imagem vive até a sessão a largar, e a sessão copia o bloco.
        let status = unsafe {
            let Some(image) = sample.image_buffer() else { return self.pace.queued() };
            let at = sample.presentation_time_stamp();
            self.session.encode_frame_with_output_handler(&image, at, kCMTimeInvalid, None, null_mut(), RcBlock::as_ptr(&done))
        };
        if status != 0 {
            self.pace.queued();
        }
        if status != 0 && !self.failed.swap(true, Ordering::Relaxed) {
            let _ = self.output.send(Media::Problem(format!("o Mac deixou de codificar a imagem (erro {status})")));
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: ninguém volta a usar a sessão.
        unsafe { self.session.invalidate() }
    }
}

fn media(coded: &CMSampleBuffer) -> Option<Media> {
    // SAFETY: copia-se exatamente o tamanho que o bloco diz ter.
    let (units, seconds) = unsafe {
        let block = coded.data_buffer()?;
        let mut units = vec![0u8; block.data_length()];
        let status = block.copy_data_bytes(0, units.len(), NonNull::new(units.as_mut_ptr())?.cast());
        ((status == 0).then_some(units)?, coded.presentation_time_stamp().seconds())
    };
    let (key, data) = annexb::convert(&units, || sets(coded))?;
    Some(Media::Video { key, micros: (seconds * 1e6) as u64, data: std::sync::Arc::new(data) })
}

/// SPS e PPS desta imagem.
fn sets(coded: &CMSampleBuffer) -> Vec<Vec<u8>> {
    let mut found = vec![];
    // SAFETY: cada conjunto é copiado enquanto a descrição, que o guarda, está viva.
    unsafe {
        let Some(format) = coded.format_description() else { return found };
        let mut count = 1;
        while found.len() < count {
            let (mut data, mut size) = (null(), 0);
            if CMVideoFormatDescriptionGetH264ParameterSetAtIndex(&format, found.len(), &mut data, &mut size, &mut count, null_mut()) != 0 || data.is_null() {
                break;
            }
            found.push(std::slice::from_raw_parts(data, size).to_vec());
        }
    }
    found
}
