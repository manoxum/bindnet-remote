//! A forma da imagem que o descodificador dá: tamanhos e cores.
use windows::Win32::Media::MediaFoundation::*;

/// O que muda a conversão para o ecrã.
#[derive(Clone, Copy, PartialEq)]
pub struct Form {
    /// O tamanho guardado, múltiplo de 16.
    pub stored: (u32, u32),
    /// A parte que se vê: esquerda, cima, largura e altura.
    pub shown: [u32; 4],
    pub bt709: bool,
    pub full_range: bool,
}

pub fn form(kind: &IMFMediaType) -> Form {
    // SAFETY: só lê atributos; os que faltarem ficam pelo que é habitual.
    unsafe {
        let size = kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
        let stored = ((size >> 32) as u32, size as u32);
        let mut area = MFVideoArea::default();
        let bytes = std::slice::from_raw_parts_mut((&raw mut area).cast::<u8>(), size_of::<MFVideoArea>());
        let known = kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok() && area.Area.cx > 0 && area.Area.cy > 0;
        let shown = if known {
            [area.OffsetX.value.max(0) as u32, area.OffsetY.value.max(0) as u32, area.Area.cx as u32, area.Area.cy as u32]
        } else {
            [0, 0, stored.0, stored.1]
        };
        // Sem nada dito, a alta definição é BT.709 e o resto BT.601.
        let bt709 = kind.GetUINT32(&MF_MT_YUV_MATRIX).map_or(stored.1 >= 720, |matrix| matrix != MFVideoTransferMatrix_BT601.0 as u32);
        let full_range = kind.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|range| range == MFNominalRange_0_255.0 as u32);
        Form { stored, shown, bt709, full_range }
    }
}
