//! Um codificador do Media Foundation, que se desliga ao ser largado. O da placa gráfica trabalha em fios
//! seus: só largado, ficava vivo com a memória da placa (68 MB medidos por captura), até ela se esgotar.
use std::ops::Deref;

use anyhow::{Context, Result};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Interface;

pub struct Codec {
    transform: IMFTransform,
    /// Quem o criou, se for da placa gráfica: é também quem o desliga.
    maker: Option<IMFActivate>,
}

impl Codec {
    pub fn hardware(maker: IMFActivate) -> Result<Codec> {
        // SAFETY: objeto do sistema, desligado no `Drop`.
        let transform = unsafe { maker.ActivateObject::<IMFTransform>()? };
        Ok(Codec { transform, maker: Some(maker) })
    }

    /// O que vem com o Windows e usa o processador.
    pub fn software() -> Result<Codec> {
        // SAFETY: classe do próprio Windows.
        let transform = unsafe { CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER) }.context("este Windows não tem codificador H.264")?;
        Ok(Codec { transform, maker: None })
    }
}

impl Deref for Codec {
    type Target = IMFTransform;

    fn deref(&self) -> &IMFTransform {
        &self.transform
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        let Some(maker) = &self.maker else { return };
        // SAFETY: fim documentado de um codificador assíncrono. O que ele não souber fazer, recusa.
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
            if let Ok(running) = self.transform.cast::<IMFShutdown>() {
                let _ = running.Shutdown();
            }
            let _ = maker.ShutdownObject();
        }
    }
}
