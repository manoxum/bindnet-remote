//! A imagem que entra no codificador e a unidade H.264 que dele sai.
use anyhow::{Context, Result};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::core::Interface;

/// A imagem na própria placa, para o codificador dela.
pub fn surface(texture: &ID3D11Texture2D) -> Result<IMFSample> {
    // SAFETY: a textura é NV12 e o buffer guarda uma referência dela.
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
        buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
        wrap(&buffer)
    }
}

/// A imagem copiada para a memória, para o codificador do processador.
pub fn memory(device: &ID3D11Device, context: &ID3D11DeviceContext, texture: &ID3D11Texture2D) -> Result<IMFSample> {
    // SAFETY: a cópia legível tem o mesmo tamanho; lêem-se só as linhas que existem nos dois.
    unsafe {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut about);
        about.Usage = D3D11_USAGE_STAGING;
        about.BindFlags = 0;
        about.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut copy = None;
        device.CreateTexture2D(&about, None, Some(&mut copy))?;
        let copy = copy.context("sem cópia da imagem")?;
        context.CopyResource(&copy, texture);
        let (width, height) = (about.Width as usize, about.Height as usize);
        let total = width * height * 3 / 2;
        let buffer = MFCreateMemoryBuffer(total as u32)?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut into = std::ptr::null_mut();
        let locked = buffer.Lock(&mut into, None, None);
        if locked.is_ok() {
            // No NV12 as cores vêm logo a seguir às linhas da luz.
            for row in 0..height * 3 / 2 {
                let from = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(from, into.add(row * width), width);
            }
            buffer.Unlock()?;
        }
        context.Unmap(&copy, 0);
        locked?;
        buffer.SetCurrentLength(total as u32)?;
        wrap(&buffer)
    }
}

fn wrap(buffer: &IMFMediaBuffer) -> Result<IMFSample> {
    // SAFETY: amostra nova com um só buffer.
    unsafe {
        let sample = MFCreateSample()?;
        sample.AddBuffer(buffer)?;
        Ok(sample)
    }
}

/// Os bytes da amostra e se se pode começar a ver por ela.
pub fn read(sample: &IMFSample) -> Result<(bool, Vec<u8>)> {
    // SAFETY: o ponteiro vale entre o `Lock` e o `Unlock`, e copia-se o que ele diz ter.
    unsafe {
        let key = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut length))?;
        let bytes = std::slice::from_raw_parts(data, length as usize).to_vec();
        buffer.Unlock()?;
        Ok((key, bytes))
    }
}
