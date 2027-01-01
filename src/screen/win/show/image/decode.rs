//! H.264 descodificado pela placa gráfica (Media Foundation), cada imagem entregue logo que fica pronta.
use std::mem::ManuallyDrop;

use anyhow::{Context, Result};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Interface;

use super::form::{Form, form};

/// Uma imagem NV12 na placa: a textura é partilhada com as outras e `slice` diz qual delas é.
pub struct Frame {
    pub texture: ID3D11Texture2D,
    pub slice: u32,
    pub form: Form,
    #[cfg_attr(not(test), expect(dead_code, reason = "só as medidas o leem"))]
    pub micros: u64,
    /// Enquanto viver, o descodificador não escreve por cima.
    _sample: IMFSample,
}

pub struct Decoder {
    transform: IMFTransform,
    form: Form,
    _manager: IMFDXGIDeviceManager,
}

impl Decoder {
    pub fn open(device: &ID3D11Device) -> Result<Decoder> {
        // SAFETY: preparação documentada do descodificador, pela ordem pedida.
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).context("este Windows não tem descodificador H.264")?;
            let about = transform.GetAttributes()?;
            anyhow::ensure!(about.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) != 0, "o descodificador não usa a placa gráfica");
            about.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let (mut token, mut made) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut made)?;
            let manager = made.context("sem gestor da placa")?;
            manager.ResetDevice(device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize).context("a placa gráfica não descodifica H.264")?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            transform.SetInputType(0, &input, 0)?;
            let mut decoder = Decoder { transform, form: Form { stored: (0, 0), shown: [0; 4], bt709: true, full_range: false }, _manager: manager };
            decoder.choose_output()?;
            decoder.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            decoder.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(decoder)
        }
    }

    fn choose_output(&mut self) -> Result<()> {
        // SAFETY: lê os tipos que o próprio descodificador oferece.
        unsafe {
            for index in 0.. {
                let kind = self.transform.GetOutputAvailableType(0, index).context("o descodificador não dá NV12")?;
                if kind.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                    continue;
                }
                self.transform.SetOutputType(0, &kind, 0)?;
                self.form = form(&kind);
                break;
            }
        }
        Ok(())
    }

    /// Junta uma unidade e devolve a imagem mais recente que já saiu.
    pub fn decode(&mut self, unit: &[u8], micros: u64) -> Result<Option<Frame>> {
        // SAFETY: o buffer tem o tamanho da unidade e escreve-se entre `Lock` e `Unlock`.
        unsafe {
            let buffer = MFCreateMemoryBuffer(unit.len() as u32)?;
            let mut into = std::ptr::null_mut();
            buffer.Lock(&mut into, None, None)?;
            std::ptr::copy_nonoverlapping(unit.as_ptr(), into, unit.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(unit.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(micros as i64 * 10)?;
            let mut newest = None;
            if let Err(problem) = self.transform.ProcessInput(0, &sample, 0) {
                // Cheio: tira-se o que tem e entrega-se outra vez.
                anyhow::ensure!(problem.code() == MF_E_NOTACCEPTING, problem);
                newest = self.drain()?;
                self.transform.ProcessInput(0, &sample, 0)?;
            }
            Ok(self.drain()?.or(newest))
        }
    }

    fn drain(&mut self) -> Result<Option<Frame>> {
        let mut newest = None;
        loop {
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER::default()];
            // SAFETY: com a placa, é o descodificador que dá a amostra; o que ele der passa a ser nosso.
            let (done, sample) = unsafe {
                let done = self.transform.ProcessOutput(0, &mut buffers, &mut 0);
                let [mut buffer] = buffers;
                ManuallyDrop::drop(&mut buffer.pEvents);
                (done, ManuallyDrop::take(&mut buffer.pSample))
            };
            match done {
                Ok(()) => newest = Some(self.frame(sample.context("o descodificador não deu a imagem")?)?),
                Err(problem) if problem.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(newest),
                Err(problem) if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose_output()?,
                Err(problem) => return Err(problem).context("a descodificação falhou"),
            }
        }
    }

    fn frame(&self, sample: IMFSample) -> Result<Frame> {
        // SAFETY: a amostra é da placa: o seu buffer guarda a textura e o índice dela.
        unsafe {
            let buffer: IMFDXGIBuffer = sample.GetBufferByIndex(0)?.cast().context("a imagem não ficou na placa gráfica")?;
            let mut texture: Option<ID3D11Texture2D> = None;
            buffer.GetResource(&ID3D11Texture2D::IID, (&raw mut texture).cast())?;
            let slice = buffer.GetSubresourceIndex()?;
            Ok(Frame {
                texture: texture.context("sem textura")?,
                slice,
                form: self.form,
                micros: (sample.GetSampleTime().unwrap_or(0) / 10) as u64,
                _sample: sample,
            })
        }
    }
}
