//! A captura pelo Windows.Graphics.Capture, de um monitor ou de uma só janela, com ou sem a seta.
use anyhow::{Context, Result};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Interface, factory};

/// Imagens que o sistema guarda: a que se está a converter e a seguinte.
const BUFFERS: i32 = 2;

pub struct Capture {
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: (u32, u32),
}

impl Capture {
    /// `what` é `screen` (o monitor principal) ou `window:<identificador>`.
    pub fn start(device: &ID3D11Device, what: &str, cursor: bool) -> Result<Capture> {
        // SAFETY: objetos do sistema acabados de criar e identificadores que ele próprio valida.
        let (device, item) = unsafe {
            let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?;
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().context("este Windows é antigo demais para mostrar o ecrã")?;
            let item: GraphicsCaptureItem = match what.strip_prefix("window:") {
                Some(handle) => interop.CreateForWindow(HWND(handle.parse::<isize>()? as *mut _)).context("a janela já não existe")?,
                None => interop.CreateForMonitor(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)).context("não há ecrã para captar")?,
            };
            (inspectable.cast::<IDirect3DDevice>()?, item)
        };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, BUFFERS, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // O Windows 10 não deixa tirar o contorno amarelo; fica com ele.
        let _ = session.SetIsCursorCaptureEnabled(cursor);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Capture { device, pool, session, size: (size.Width as u32, size.Height as u32) })
    }

    /// Põe ou tira a seta das imagens seguintes, sem parar a captura.
    pub fn show_pointer(&self, on: bool) {
        let _ = self.session.SetIsCursorCaptureEnabled(on);
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// A imagem mais recente, se houve alguma desde a última vez. A textura só vale enquanto a
    /// imagem não for largada.
    pub fn newest(&mut self) -> Result<Option<(Direct3D11CaptureFrame, ID3D11Texture2D)>> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(None) };
        let size = frame.ContentSize()?;
        let now = (size.Width.max(1) as u32, size.Height.max(1) as u32);
        if now != self.size {
            // A janela ou o ecrã mudou de tamanho: as imagens seguintes já vêm no novo.
            self.pool.Recreate(&self.device, DirectXPixelFormat::B8G8R8A8UIntNormalized, BUFFERS, size)?;
            self.size = now;
            return Ok(None);
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: a superfície de uma captura é sempre uma textura do Direct3D 11.
        let texture = unsafe { access.GetInterface::<ID3D11Texture2D>()? };
        Ok(Some((frame, texture)))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
