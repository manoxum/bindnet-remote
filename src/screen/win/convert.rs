//! De BGRA, como o ecrã vem, para NV12 no tamanho pedido, tudo na placa gráfica.
use std::mem::ManuallyDrop;

use anyhow::{Context, Result};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::core::Interface;

/// Imagens convertidas em roda: o codificador ainda pode ter a anterior.
const KEPT: usize = 4;
/// Saída em BT.709 com a gama de televisão (16 a 235).
const BT709: u32 = 1 << 2 | 1 << 4;

pub struct Converter {
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    enumerator: ID3D11VideoProcessorEnumerator,
    outputs: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    next: usize,
}

impl Converter {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, from: (u32, u32), to: (u32, u32)) -> Result<Converter> {
        let (video, context): (ID3D11VideoDevice, ID3D11VideoContext) = (device.cast()?, context.cast()?);
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: from.0,
            InputHeight: from.1,
            OutputWidth: to.0,
            OutputHeight: to.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            ..Default::default()
        };
        let surface = D3D11_TEXTURE2D_DESC {
            Width: to.0,
            Height: to.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        // SAFETY: descrições completas e ponteiros de saída locais.
        unsafe {
            let enumerator = video.CreateVideoProcessorEnumerator(&content).context("a placa gráfica não converte a imagem")?;
            let processor = video.CreateVideoProcessor(&enumerator, 0)?;
            context.VideoProcessorSetStreamColorSpace(&processor, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE::default());
            context.VideoProcessorSetOutputColorSpace(&processor, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: BT709 });
            let view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            let mut outputs = Vec::with_capacity(KEPT);
            for _ in 0..KEPT {
                let (mut texture, mut output) = (None, None);
                device.CreateTexture2D(&surface, None, Some(&mut texture))?;
                let texture = texture.context("sem textura")?;
                video.CreateVideoProcessorOutputView(&texture, &enumerator, &view, Some(&mut output))?;
                outputs.push((texture, output.context("sem saída da conversão")?));
            }
            Ok(Converter { video, context, processor, enumerator, outputs, next: 0 })
        }
    }

    pub fn convert(&mut self, picture: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
        self.next = (self.next + 1) % KEPT;
        let (texture, output) = &self.outputs[self.next];
        let view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
        // SAFETY: a textura de entrada vive durante a chamada e a vista é largada a seguir.
        unsafe {
            let mut input = None;
            self.video.CreateVideoProcessorInputView(picture, &self.enumerator, &view, Some(&mut input))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(input), ..Default::default() };
            let done = self.context.VideoProcessorBlt(&self.processor, output, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done?;
        }
        Ok(texture.clone())
    }
}
