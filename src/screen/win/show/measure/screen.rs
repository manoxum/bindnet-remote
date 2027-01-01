//! Ver no próprio monitor quando a imagem muda.
use std::sync::mpsc::Receiver;

use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{DXGI_OUTDUPL_FRAME_INFO, IDXGIDevice, IDXGIOutput1};
use windows::core::Interface;

use crate::screen::win::device;

/// O instante em que o monitor principal troca de cor no centro, até o pedirem para parar.
pub fn watch(stop: Receiver<()>) -> Vec<(i64, bool)> {
    let (card, context) = device::create().unwrap();
    let mut changes: Vec<(i64, bool)> = Vec::new();
    // SAFETY: cópia de um ponto do ecrã para memória nossa, entre pedir e largar cada imagem.
    unsafe {
        let output: IDXGIOutput1 = card.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().EnumOutputs(0).unwrap().cast().unwrap();
        let screen = output.DuplicateOutput(&card).unwrap();
        while stop.try_recv().is_err() {
            let (mut about, mut found) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if screen.AcquireNextFrame(50, &mut about, &mut found).is_err() {
                continue;
            }
            if let (Some(found), true) = (found, about.LastPresentTime != 0) {
                let whole: ID3D11Texture2D = found.cast().unwrap();
                let mut shape = D3D11_TEXTURE2D_DESC::default();
                whole.GetDesc(&mut shape);
                let middle =
                    D3D11_BOX { left: shape.Width / 2, top: shape.Height / 2, front: 0, right: shape.Width / 2 + 1, bottom: shape.Height / 2 + 1, back: 1 };
                let (usage, access) = (D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32);
                let one = D3D11_TEXTURE2D_DESC { Width: 1, Height: 1, Usage: usage, BindFlags: 0, CPUAccessFlags: access, MiscFlags: 0, ..shape };
                let mut point = None;
                card.CreateTexture2D(&one, None, Some(&mut point)).unwrap();
                let (point, mut read) = (point.unwrap(), D3D11_MAPPED_SUBRESOURCE::default());
                context.CopySubresourceRegion(&point, 0, 0, 0, 0, &whole, 0, Some(&middle));
                context.Map(&point, 0, D3D11_MAP_READ, 0, Some(&mut read)).unwrap();
                let green = *read.pData.cast::<u8>().add(1);
                context.Unmap(&point, 0);
                let light = green > 128;
                if changes.last().is_none_or(|(_, before)| *before != light) {
                    changes.push((about.LastPresentTime, light));
                }
            }
            screen.ReleaseFrame().unwrap();
        }
    }
    changes
}
