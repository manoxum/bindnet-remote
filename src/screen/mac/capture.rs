//! Uma captura do ScreenCaptureKit, do ecrã ou do som do sistema. É a única forma que a Apple
//! mantém, e exige a autorização «Gravação do ecrã».
use anyhow::{Context, Result, anyhow, ensure};
use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, DispatchQueueAttr};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput, SCStreamOutputType};
use tokio::sync::oneshot;

use crate::input::mac::{displays, permit};

/// O que a captura dá, num fio do sistema.
pub enum Taken<'a> {
    Sample(&'a CMSampleBuffer),
    /// Acabou sem lho pedirem: autorização retirada, ecrã desligado.
    Stopped(String),
}

type Take = Box<dyn Fn(Taken) + Send + Sync>;

define_class!(
    // SAFETY: NSObject não impõe nada a quem deriva dele, e não há `Drop` próprio.
    #[unsafe(super(NSObject))]
    #[name = "BindnetScreenReceiver"]
    #[ivars = Take]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}

    unsafe impl SCStreamOutput for Receiver {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sample(&self, _: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            (self.ivars())(Taken::Sample(sample));
        }
    }

    unsafe impl SCStreamDelegate for Receiver {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            (self.ivars())(Taken::Stopped(error.localizedDescription().to_string()));
        }
    }
);

impl Receiver {
    fn new(take: Take) -> Retained<Receiver> {
        let this = Self::alloc().set_ivars(take);
        // SAFETY: é o `init` de NSObject, com a assinatura dele.
        unsafe { msg_send![super(this), init] }
    }
}

/// Para quando é largada.
pub struct Capture(Retained<SCStream>);

// SAFETY: o SCStream recebe chamadas de qualquer fio; aqui só se lhe pede que pare.
unsafe impl Send for Capture {}
unsafe impl Sync for Capture {}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: parar não exige resposta, e parar duas vezes só dá um erro que se ignora.
        unsafe { self.0.stopCaptureWithCompletionHandler(None) }
    }
}

/// Começa a capturar o ecrã principal como `settings` mandar. `kind` escolhe imagem ou som.
pub async fn start(
    kind: SCStreamOutputType,
    settings: impl Fn() -> Retained<SCStreamConfiguration> + Send + 'static,
    take: impl Fn(Taken) + Send + Sync + 'static,
) -> Result<Capture> {
    ensure!(permit::screen(), permit::NO_SCREEN);
    let (tell, told) = oneshot::channel();
    let once = std::sync::Mutex::new(Some((tell, Box::new(take) as Take)));
    {
        // O sistema chama isto num fio dele, uma vez.
        let ready = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
            let Some((tell, take)) = once.lock().unwrap().take() else { return };
            // SAFETY: um dos dois é nulo e o outro um objeto válido durante esta chamada.
            let opened = match unsafe { (content.as_ref(), error.as_ref()) } {
                (Some(content), _) => open(content, kind, &settings(), take),
                (_, error) => {
                    Err(anyhow!("o macOS não deixou ver o ecrã: {}", error.map(|error| error.localizedDescription().to_string()).unwrap_or_default()))
                }
            };
            let _ = tell.send(opened);
        });
        // SAFETY: o bloco tem a forma pedida e o sistema guarda a sua própria cópia.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&ready) };
    }
    told.await.context("o macOS não respondeu ao pedido do ecrã")?
}

fn open(content: &SCShareableContent, kind: SCStreamOutputType, settings: &SCStreamConfiguration, take: Take) -> Result<Capture> {
    let (main, _) = displays::main();
    let receiver = Receiver::new(take);
    let attributes = DispatchQueueAttr::with_qos_class(DispatchQueueAttr::SERIAL, DispatchQoS::UserInteractive, 0);
    let queue = DispatchQueue::new("bindnet.screen", Some(&attributes));
    // SAFETY: objetos acabados de criar e com os tipos que cada método pede; o SCStream guarda
    // o recetor enquanto existir.
    unsafe {
        let displays = content.displays();
        let display =
            displays.iter().find(|display| display.displayID() == main).or_else(|| displays.firstObject()).context("o Mac não tem nenhum ecrã ligado")?;
        let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::new());
        let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, settings, Some(ProtocolObject::from_ref(&*receiver)));
        stream
            .addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*receiver), kind, Some(&queue))
            .map_err(|error| anyhow!("a captura não abriu: {}", error.localizedDescription()))?;
        let failed = RcBlock::new(move |error: *mut NSError| {
            if let Some(error) = error.as_ref() {
                (receiver.ivars())(Taken::Stopped(error.localizedDescription().to_string()));
            }
        });
        stream.startCaptureWithCompletionHandler(Some(&failed));
        Ok(Capture(stream))
    }
}
