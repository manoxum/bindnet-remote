//! A pega da doca: um traço verde ao meio da base do monitor, a dizer que os comandos sobem dali. Vai na própria
//! imagem: uma janela por cima dela obrigava o Windows a compor o ecrã, e atrasava-a.
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{ID3D11DeviceContext1, ID3D11VideoProcessorOutputView};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

/// O verde do Bindnet no escuro, o mesmo da doca.
const GREEN: [f32; 4] = [0x1f as f32 / 255.0, 0xbf as f32 / 255.0, 0x86 as f32 / 255.0, 1.0];
/// Largura, altura e distância à base, em píxeis a 100 %.
const WIDE: i32 = 80;
const TALL: i32 = 4;
const LIFT: i32 = 4;

pub struct Handle {
    context: ID3D11DeviceContext1,
    window: HWND,
}

impl Handle {
    pub fn new(context: ID3D11DeviceContext1, window: HWND) -> Handle {
        Handle { context, window }
    }

    /// Depois da imagem e antes de ela ir ao monitor; com a doca à vista (`kept`) não faz falta.
    pub fn draw(&self, output: &ID3D11VideoProcessorOutputView, size: (u32, u32), kept: u32) {
        if kept > 0 {
            return;
        }
        // SAFETY: só lê, da janela da imagem; a vista é a da imagem que se está a desenhar.
        unsafe {
            let dots = GetDpiForWindow(self.window.0).max(96) as i32;
            self.context.ClearView(output, &GREEN, Some(&[spot(size, dots)]));
        }
    }
}

pub fn spot((width, height): (u32, u32), dots: i32) -> RECT {
    let unit = |size: i32| size * dots / 96;
    let (left, bottom) = ((width as i32 - unit(WIDE)) / 2, height as i32 - unit(LIFT));
    RECT { left, top: bottom - unit(TALL), right: left + unit(WIDE), bottom }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::core::Interface;

    use super::*;
    use crate::screen::win::device;

    #[test]
    fn it_sits_in_the_middle_of_the_base() {
        assert_eq!(spot((1920, 1080), 96), RECT { left: 920, top: 1072, right: 1000, bottom: 1076 });
        assert_eq!(spot((3840, 2160), 192), RECT { left: 1840, top: 2144, right: 2000, bottom: 2152 });
    }

    /// Só na placa se sabe se ela aceita pintar na saída do conversor de vídeo.
    #[test]
    #[ignore = "precisa de uma placa gráfica: não abre janelas"]
    fn the_card_paints_it_and_nothing_else() {
        let (size, mut about) = ((640, 360), D3D11_TEXTURE2D_DESC::default());
        (about.Width, about.Height, about.MipLevels, about.ArraySize) = (size.0, size.1, 1, 1);
        (about.Format, about.SampleDesc) = (DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC { Count: 1, Quality: 0 });
        about.BindFlags = D3D11_BIND_RENDER_TARGET.0 as u32;
        let (card, context) = device::create().unwrap();
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputWidth: 640, InputHeight: 360, OutputWidth: 640, OutputHeight: 360, ..Default::default() };
        // SAFETY: descrições completas, saídas locais, e a cópia só se lê enquanto está aberta.
        unsafe {
            let (mut image, mut copy, mut output) = (None, None, None);
            card.CreateTexture2D(&about, None, Some(&mut image)).unwrap();
            (about.BindFlags, about.Usage, about.CPUAccessFlags) = (0, D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32);
            card.CreateTexture2D(&about, None, Some(&mut copy)).unwrap();
            let (image, copy) = (image.unwrap(), copy.unwrap());
            let video: ID3D11VideoDevice = card.cast().unwrap();
            let enumerator = video.CreateVideoProcessorEnumerator(&content).unwrap();
            let view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            video.CreateVideoProcessorOutputView(&image, &enumerator, &view, Some(&mut output)).unwrap();
            let output = output.unwrap();
            let handle = Handle::new(context.cast().unwrap(), HWND::default());
            handle.context.ClearView(&output, &[0.0, 0.0, 0.0, 1.0], None);
            handle.draw(&output, size, 0);
            context.CopyResource(&copy, &image);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map)).unwrap();
            let bytes = std::slice::from_raw_parts(map.pData.cast::<u8>(), (map.RowPitch * size.1) as usize);
            let at = |x: u32, y: u32| &bytes[(y * map.RowPitch + x * 4) as usize..][..3];
            assert_eq!((at(320, 353), at(280, 352), at(359, 355)), (&[0x86, 0xbf, 0x1f][..], &[0x86, 0xbf, 0x1f][..], &[0x86, 0xbf, 0x1f][..]));
            assert_eq!((at(320, 351), at(320, 356), at(279, 353), at(360, 353)), (&[0; 3][..], &[0; 3][..], &[0; 3][..], &[0; 3][..]));
            context.Unmap(&copy, 0);
        }
    }
}
