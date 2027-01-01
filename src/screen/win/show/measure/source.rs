//! As imagens da medida: ruído que muda e um centro que troca entre preto e branco.
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};

use crate::screen::win::device;
use crate::screen::win::encoder::{Encoder, Shape};

const SIZE: (u32, u32) = (1920, 1080);
/// De quantas em quantas imagens o centro troca de cor.
pub const FLIP: u64 = 20;

/// Ruído que muda, para a imagem custar o que custa uma verdadeira, e o centro de uma só cor.
fn picture(card: &ID3D11Device, number: u64) -> ID3D11Texture2D {
    let (wide, tall) = (SIZE.0 as usize, SIZE.1 as usize);
    let mut bytes = vec![128u8; wide * tall * 3 / 2];
    let light = if number / FLIP % 2 == 1 { 235 } else { 16 };
    for (at, byte) in bytes[..wide * tall].iter_mut().enumerate() {
        let (x, y) = (at % wide, at / wide);
        let middle = x.abs_diff(wide / 2) < 250 && y.abs_diff(tall / 2) < 250;
        *byte = if middle { light } else { 60 + ((x / 8 * 31 + y / 8 * 17 + number as usize % 4 * 13) % 90) as u8 };
    }
    let about = D3D11_TEXTURE2D_DESC {
        Width: SIZE.0,
        Height: SIZE.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: bytes.as_ptr().cast(), SysMemPitch: SIZE.0, SysMemSlicePitch: 0 };
    let mut made = None;
    // SAFETY: descrição completa, com os bytes que ela pede.
    unsafe { card.CreateTexture2D(&about, Some(&data), Some(&mut made)).unwrap() };
    made.unwrap()
}

/// As imagens já codificadas: a medida começa no envio.
pub fn encoded(frames: u64) -> Vec<Vec<u8>> {
    let (card, context) = device::create().unwrap();
    let mut encoder = Encoder::open(&card, &context, Shape { size: SIZE, fps: 60, rate: 20000 }).unwrap();
    let mut out = Vec::new();
    for number in 0..frames {
        let micros = (number + 1) * 16_667;
        for (key, unit) in encoder.encode(&picture(&card, number), micros).unwrap() {
            out.push([&[u8::from(key)][..], &((out.len() as u64 + 1) * 16_667).to_be_bytes(), &unit].concat());
        }
    }
    out
}
