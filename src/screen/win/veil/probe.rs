//! O brilho de uma captura, lido em poucos pontos: o bastante para ver se ficou preta ou vazia.
use anyhow::{Context, Result};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIDE: u32 = 8;

pub fn light(device: &ID3D11Device, context: &ID3D11DeviceContext, picture: &ID3D11Texture2D) -> Result<f32> {
    let mut about = D3D11_TEXTURE2D_DESC::default();
    let into = D3D11_TEXTURE2D_DESC {
        Width: SIDE * SIDE,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    // SAFETY: cada cópia é de um píxel dentro das duas texturas; lê-se só a linha criada aqui.
    unsafe {
        picture.GetDesc(&mut about);
        let mut row = None;
        device.CreateTexture2D(&into, None, Some(&mut row))?;
        let row = row.context("sem textura para olhar a imagem")?;
        for at in 0..SIDE * SIDE {
            let (x, y) = ((at % SIDE * 2 + 1) * about.Width / (SIDE * 2), (at / SIDE * 2 + 1) * about.Height / (SIDE * 2));
            let one = D3D11_BOX { left: x, top: y, front: 0, right: x + 1, bottom: y + 1, back: 1 };
            context.CopySubresourceRegion(&row, 0, at, 0, 0, picture, 0, Some(&one));
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&row, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let pixels = std::slice::from_raw_parts(mapped.pData as *const u8, (SIDE * SIDE * 4) as usize);
        let sum: f32 = pixels.chunks(4).map(|p| (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0 * f32::from(p[3]) / 255.0).sum();
        context.Unmap(&row, 0);
        Ok(sum / (SIDE * SIDE) as f32)
    }
}
