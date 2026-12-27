//! O que se pede ao codificador da placa gráfica: cada imagem sai logo, sem esperar por outras.
use objc2_core_foundation::{CFBoolean, CFNumber, CFString, CFType};
use objc2_video_toolbox::*;

/// Poucas imagens-chave: cada uma gasta o débito de várias e nota-se. Uma falha não espera
/// por elas, porque a imagem recomeça.
const KEY_SECONDS: u32 = 10;

/// `rate` em kbit/s. Nem todos os Macs aceitam tudo: o que recusarem fica como estava.
pub fn apply(session: &VTCompressionSession, fps: u32, rate: u32) {
    let number = |value: u32| CFNumber::new_i32(value as i32);
    let set = |key: &CFString, value: &CFType| {
        // SAFETY: cada chave leva o tipo de valor que o sistema documenta para ela.
        unsafe { VTSessionSetProperty(session, key, Some(value)) }
    };
    // SAFETY: constantes do sistema, sempre válidas.
    unsafe {
        set(kVTCompressionPropertyKey_RealTime, CFBoolean::new(true));
        set(kVTCompressionPropertyKey_AllowFrameReordering, CFBoolean::new(false));
        // O perfil restrito é o do modo de baixa latência; os Macs sem ele ficam no normal.
        if set(kVTCompressionPropertyKey_ProfileLevel, kVTProfileLevel_H264_ConstrainedHigh_AutoLevel) != 0 {
            set(kVTCompressionPropertyKey_ProfileLevel, kVTProfileLevel_H264_High_AutoLevel);
        }
        set(kVTCompressionPropertyKey_AverageBitRate, &number(rate.saturating_mul(1000)));
        set(kVTCompressionPropertyKey_ExpectedFrameRate, &number(fps));
        set(kVTCompressionPropertyKey_MaxKeyFrameInterval, &number(fps * KEY_SECONDS));
        set(kVTCompressionPropertyKey_MaxFrameDelayCount, &number(0));
    }
}
