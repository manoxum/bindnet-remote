//! O codificador em marcha. O da placa gráfica avisa por acontecimentos quando quer uma imagem e
//! quando tem uma pronta; o do processador responde na própria chamada.
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::core::Interface;

use super::mft::{self, Shape};
use super::sample;

// Quanto se espera pela imagem antes de dar a seguinte, e por um codificador calado.
const PATIENCE: Duration = Duration::from_millis(100);
const STUCK: Duration = Duration::from_secs(3);

pub struct Encoder {
    transform: IMFTransform,
    /// Só o da placa; e quantas imagens já pediu.
    events: Option<IMFMediaEventGenerator>,
    wanted: u32,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    _manager: Option<IMFDXGIDeviceManager>,
}

impl Encoder {
    pub fn open(device: &ID3D11Device, context: &ID3D11DeviceContext, shape: Shape) -> Result<Encoder> {
        for transform in mft::hardware() {
            if let Ok(encoder) = Encoder::start(transform, true, device, context, shape) {
                return Ok(encoder);
            }
        }
        Encoder::start(mft::software()?, false, device, context, shape)
    }

    fn start(transform: IMFTransform, card: bool, device: &ID3D11Device, context: &ID3D11DeviceContext, shape: Shape) -> Result<Encoder> {
        let (mut manager, mut events) = (None, None);
        // SAFETY: preparação documentada de um codificador, pela ordem pedida.
        unsafe {
            if card {
                transform.GetAttributes()?.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
                let (mut token, mut made) = (0, None);
                MFCreateDXGIDeviceManager(&mut token, &mut made)?;
                let made = made.context("sem gestor da placa")?;
                made.ResetDevice(device, token)?;
                transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, made.as_raw() as usize)?;
                manager = Some(made);
                events = Some(transform.cast::<IMFMediaEventGenerator>()?);
            }
            mft::configure(&transform, shape)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        }
        Ok(Encoder { transform, events, wanted: 0, device: device.clone(), context: context.clone(), _manager: manager })
    }

    /// Entrega uma imagem e devolve o que ficou pronto: nada enquanto o codificador a guardar.
    pub fn encode(&mut self, picture: &ID3D11Texture2D, micros: u64) -> Result<Vec<(bool, Vec<u8>)>> {
        let input = if self.events.is_some() { sample::surface(picture)? } else { sample::memory(&self.device, &self.context, picture)? };
        // SAFETY: o tempo é em décimos de microssegundo.
        unsafe { input.SetSampleTime(micros as i64 * 10)? };
        let mut ready = Vec::new();
        let Some(events) = self.events.clone() else {
            // SAFETY: entrada configurada em `start`.
            unsafe { self.transform.ProcessInput(0, &input, 0)? };
            while let Some(unit) = self.output()? {
                ready.push(unit);
            }
            return Ok(ready);
        };
        let (mut given, start) = (false, Instant::now());
        loop {
            if !given && self.wanted > 0 {
                // SAFETY: o codificador pediu esta entrada.
                unsafe { self.transform.ProcessInput(0, &input, 0)? };
                (given, self.wanted) = (true, self.wanted - 1);
            }
            // SAFETY: lê o próximo aviso do codificador, sem esperar por ele.
            let event = match unsafe { events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => event,
                Err(problem) if problem.code() == MF_E_NO_EVENTS_AVAILABLE => {
                    // Há codificadores que só entregam com a imagem seguinte.
                    if given && start.elapsed() > PATIENCE {
                        return Ok(ready);
                    }
                    anyhow::ensure!(given || start.elapsed() < STUCK, "o codificador da placa gráfica deixou de responder");
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                Err(problem) => return Err(problem.into()),
            };
            // SAFETY: aviso acabado de receber.
            let kind = unsafe { event.GetType()? } as i32;
            if kind == METransformNeedInput.0 {
                self.wanted += 1;
            } else if kind == METransformHaveOutput.0 {
                // Uma imagem por entrada: não se espera pela seguinte para a enviar.
                ready.extend(self.output()?);
                if given && !ready.is_empty() {
                    return Ok(ready);
                }
            }
        }
    }

    fn output(&mut self) -> Result<Option<(bool, Vec<u8>)>> {
        // SAFETY: a amostra é do codificador ou criada aqui com o tamanho que ele pede.
        unsafe {
            let about = self.transform.GetOutputStreamInfo(0)?;
            let ours = about.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 == 0;
            let room = if ours {
                let room = MFCreateSample()?;
                room.AddBuffer(&MFCreateMemoryBuffer(about.cbSize.max(1 << 20))?)?;
                Some(room)
            } else {
                None
            };
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(room), ..Default::default() }];
            let done = self.transform.ProcessOutput(0, &mut buffers, &mut 0);
            let [mut buffer] = buffers;
            let made = ManuallyDrop::take(&mut buffer.pSample);
            ManuallyDrop::drop(&mut buffer.pEvents);
            match done {
                Ok(()) => Ok(Some(sample::read(&made.context("o codificador não deu a imagem")?)?)),
                Err(problem) if problem.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
                Err(problem) if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.transform.SetOutputType(0, &self.transform.GetOutputAvailableType(0, 0)?, 0)?;
                    Ok(None)
                }
                Err(problem) => Err(problem).context("a codificação falhou"),
            }
        }
    }

    /// O SPS e o PPS, para os codificadores que não os repetem em cada imagem-chave.
    pub fn header(&self) -> Vec<u8> {
        // SAFETY: lê o tipo de saída já configurado para um buffer do tamanho que ele diz.
        unsafe {
            let Ok(kind) = self.transform.GetOutputCurrentType(0) else { return Vec::new() };
            let Ok(size) = kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else { return Vec::new() };
            let mut header = vec![0; size as usize];
            if kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None).is_err() {
                header.clear();
            }
            header
        }
    }
}
