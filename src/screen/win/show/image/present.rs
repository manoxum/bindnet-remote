//! Da textura da placa ao monitor: convertida e ampliada por ela, numa janela que o Windows mostra sem
//! a compor com as outras quando nada a tapa.
use std::mem::ManuallyDrop;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

use super::decode::Frame;
use super::form::Form;
use super::handle::Handle;
use super::place::fit;

/// Uma à vista, uma à espera e uma a desenhar: nunca se espera pelo monitor.
const BUFFERS: u32 = 3;
const MATRIX_BT709: u32 = 1 << 2;
const RANGE_TV: u32 = 1 << 4;
const RANGE_FULL: u32 = 2 << 4;

pub struct Presenter {
    device: ID3D11Device,
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    chain: IDXGISwapChain1,
    size: (u32, u32),
    /// A altura de baixo que fica para a doca.
    kept: u32,
    handle: Handle,
    tool: Option<Tool>,
}

/// O conversor e a saída, feitos para uma forma da imagem.
struct Tool {
    form: Form,
    processor: ID3D11VideoProcessor,
    enumerator: ID3D11VideoProcessorEnumerator,
    output: ID3D11VideoProcessorOutputView,
}

impl Presenter {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, window: HWND, size: (u32, u32)) -> Result<Presenter> {
        let about = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        // SAFETY: a janela vive mais do que a cadeia, que se larga antes de ela fechar.
        unsafe {
            let card: IDXGIDevice1 = device.cast()?;
            card.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = card.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(device, window, &about, None, None).context("a placa gráfica não mostra na janela")?;
            // Alt+Enter é do outro computador.
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES)?;
            let handle = Handle::new(context.cast()?, window);
            Ok(Presenter { device: device.clone(), video: device.cast()?, context: context.cast()?, chain, size, kept: 0, handle, tool: None })
        }
    }

    /// Sem esperar pelo monitor: se outra chegar antes de ele a mostrar, fica a mais nova.
    pub fn show(&mut self, frame: &Frame) -> Result<()> {
        if self.tool.as_ref().is_none_or(|tool| tool.form != frame.form) {
            self.tool = None;
            self.tool = Some(self.prepare(frame.form)?);
        }
        let Some(tool) = &self.tool else { return Ok(()) };
        let mut view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
        view.Anonymous.Texture2D.ArraySlice = frame.slice;
        // SAFETY: a textura vive em `frame` e a vista é largada a seguir.
        unsafe {
            let mut input = None;
            self.video.CreateVideoProcessorInputView(&frame.texture, &tool.enumerator, &view, Some(&mut input))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(input), ..Default::default() };
            let done = self.context.VideoProcessorBlt(&tool.processor, &tool.output, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done?;
            self.handle.draw(&tool.output, self.size, self.kept);
            self.chain.Present(0, DXGI_PRESENT(0)).ok().context("o monitor deixou de mostrar a imagem")?;
        }
        Ok(())
    }

    fn prepare(&self, form: Form) -> Result<Tool> {
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: form.stored.0,
            InputHeight: form.stored.1,
            OutputWidth: self.size.0,
            OutputHeight: self.size.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            ..Default::default()
        };
        let [left, top, width, height] = form.shown;
        let from = RECT { left: left as i32, top: top as i32, right: (left + width) as i32, bottom: (top + height) as i32 };
        let [x, y, wide, tall] = fit((width, height), (self.size.0, self.size.1.saturating_sub(self.kept).max(1)));
        let to = RECT { left: x, top: y, right: x + wide, bottom: y + tall };
        let space = if form.bt709 { MATRIX_BT709 } else { 0 } | if form.full_range { RANGE_FULL } else { RANGE_TV };
        // SAFETY: descrições completas e ponteiros de saída locais.
        unsafe {
            let enumerator = self.video.CreateVideoProcessorEnumerator(&content).context("a placa gráfica não converte a imagem")?;
            let processor = self.video.CreateVideoProcessor(&enumerator, 0)?;
            self.context.VideoProcessorSetStreamColorSpace(&processor, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: space });
            self.context.VideoProcessorSetOutputColorSpace(&processor, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: RANGE_FULL });
            self.context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&from));
            self.context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&to));
            // Os retoques automáticos do controlador mudam a imagem e custam tempo.
            self.context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let about = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            let mut output = None;
            self.video.CreateVideoProcessorOutputView(&back, &enumerator, &about, Some(&mut output))?;
            Ok(Tool { form, processor, enumerator, output: output.context("sem saída da conversão")? })
        }
    }

    /// O monitor mudou de tamanho; a imagem volta a aparecer com a próxima.
    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        self.tool = None;
        // SAFETY: nada usa já as imagens da cadeia.
        unsafe { self.chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))? };
        self.size = size;
        Ok(())
    }

    /// Vale a partir da próxima imagem; o resto do monitor fica preto.
    pub fn keep(&mut self, kept: u32) {
        if self.kept != kept {
            (self.kept, self.tool) = (kept, None);
        }
    }

    /// A placa ainda é a mesma (não houve suspensão nem controlador novo).
    pub fn alive(&self) -> bool {
        // SAFETY: pergunta ao próprio dispositivo.
        unsafe { self.device.GetDeviceRemovedReason() }.is_ok()
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }
}
