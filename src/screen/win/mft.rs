//! Escolher e configurar o codificador H.264 do Media Foundation para atraso mínimo.
use anyhow::{Context, Result};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

use crate::screen::KEY_SECONDS;

/// O que se pede: `rate` em kbit/s.
#[derive(Clone, Copy)]
pub struct Shape {
    pub size: (u32, u32),
    pub fps: u32,
    pub rate: u32,
}

/// Os codificadores da placa gráfica, do preferido para o menos.
pub fn hardware() -> Vec<IMFTransform> {
    let wanted = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
    let (mut list, mut count) = (std::ptr::null_mut(), 0);
    let flags = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER;
    // SAFETY: a lista devolvida tem `count` entradas, que passam a ser nossas.
    unsafe {
        if MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, flags, None, Some(&wanted), &mut list, &mut count).is_err() || list.is_null() {
            return Vec::new();
        }
        let found = (0..count as usize).filter_map(|index| (*list.add(index)).take()?.ActivateObject::<IMFTransform>().ok()).collect();
        CoTaskMemFree(Some(list as *const _));
        found
    }
}

/// O que vem com o Windows e usa o processador.
pub fn software() -> Result<IMFTransform> {
    // SAFETY: classe do próprio Windows.
    unsafe { CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER) }.context("este Windows não tem codificador H.264")
}

pub fn configure(transform: &IMFTransform, shape: Shape) -> Result<()> {
    let kind = |subtype: GUID| -> Result<IMFMediaType> {
        // SAFETY: tipo novo, preenchido com os pares que o sistema documenta.
        unsafe {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(shape.size.0) << 32 | u64::from(shape.size.1))?;
            kind.SetUINT64(&MF_MT_FRAME_RATE, u64::from(shape.fps) << 32 | 1)?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(kind)
        }
    };
    let out = kind(MFVideoFormat_H264)?;
    // SAFETY: chamadas de configuração antes de começar a codificar.
    unsafe {
        out.SetUINT32(&MF_MT_AVG_BITRATE, shape.rate.saturating_mul(1000))?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
        if let Ok(codec) = transform.cast::<ICodecAPI>() {
            // Cada codificador recusa o que não sabe; o resto fica como está.
            let set = |key: &GUID, value: VARIANT| drop(codec.SetValue(key, &value));
            set(&CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            set(&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32));
            set(&CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(shape.rate.saturating_mul(1000)));
            set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(shape.fps * KEY_SECONDS));
            set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
        }
        transform.SetOutputType(0, &out, 0).context("o codificador não aceita este tamanho")?;
        transform.SetInputType(0, &kind(MFVideoFormat_NV12)?, 0).context("o codificador não aceita a imagem")?;
    }
    Ok(())
}

/// O SPS e o PPS, para os codificadores que não os repetem em cada imagem-chave.
pub fn header(transform: &IMFTransform) -> Vec<u8> {
    // SAFETY: lê o tipo de saída já configurado para um buffer do tamanho que ele diz.
    unsafe {
        let Ok(kind) = transform.GetOutputCurrentType(0) else { return Vec::new() };
        let Ok(size) = kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else { return Vec::new() };
        let mut header = vec![0; size as usize];
        if kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None).is_err() {
            header.clear();
        }
        header
    }
}
