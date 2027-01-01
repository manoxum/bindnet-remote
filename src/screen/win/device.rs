//! A placa gráfica, partilhada pela captura, pela conversão e pelo codificador.
use std::sync::Once;

use anyhow::{Context, Result};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize};
use windows::core::Interface;

/// O COM fica carregado até o programa acabar. Sem isto, fechar a única captura descarregava-o com
/// os fios dela ainda a acabar, e o programa caía (visto num Windows real).
static KEEP_COM: Once = Once::new();

/// Prepara o fio atual para usar o COM e o Media Foundation, até ser largado.
pub struct Runtime;

impl Runtime {
    pub fn start() -> Result<Runtime> {
        // SAFETY: chamadas de arranque, desfeitas no `Drop` pelo mesmo fio.
        unsafe {
            KEEP_COM.call_once(|| {
                if let Err(problem) = CoIncrementMTAUsage() {
                    eprintln!("ecra: o COM pode descarregar ao fechar a captura: {problem}");
                }
            });
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(problem) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(problem).context("este Windows não tem o Media Foundation (nas edições N instale o «Media Feature Pack»)");
            }
        }
        Ok(Runtime)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: par do que o `start` fez.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub fn create() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    // SAFETY: os ponteiros de saída vivem até ao fim da chamada.
    unsafe {
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))
            .context("a placa gráfica não aceitou a captura")?;
    }
    let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.context("sem placa gráfica")?, context.context("sem placa gráfica")?);
    // O codificador da placa trabalha noutros fios.
    // SAFETY: interface do próprio dispositivo.
    unsafe {
        let _ = device.cast::<ID3D10Multithread>()?.SetMultithreadProtected(true);
    }
    Ok((device, context))
}

/// Se o controlador removeu, reiniciou ou travou a placa gráfica (troca de GPU híbrida,
/// suspensão, atualização do controlador): recuperável recriando tudo, não um erro definitivo.
pub fn is_device_lost(problem: &anyhow::Error) -> bool {
    problem
        .downcast_ref::<windows::core::Error>()
        .is_some_and(|error| matches!(error.code(), DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DEVICE_HUNG))
}
