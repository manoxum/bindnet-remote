//! O arrasto verdadeiro da fase 2: a mesma origem do ensaio, mas quem carrega, anda e larga é o nó
//! que controla. Cada um no seu fio, que fica no ciclo do OLE até o arrasto acabar.
use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::oneshot;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON, WindowFromPoint};

use super::{pointer, source};

/// A janela da origem que está à espera do botão.
static WINDOW: AtomicUsize = AtomicUsize::new(0);

pub fn publish(window: usize) {
    WINDOW.store(window, Ordering::SeqCst);
}

/// Perguntado mesmo antes de carregar: o cursor continua por cima da nossa janela?
pub fn still_over() -> bool {
    let (x, y) = pointer::position();
    // SAFETY: só uma pergunta.
    let under = unsafe { WindowFromPoint(POINT { x, y }) } as usize;
    let over = under != 0 && under == WINDOW.load(Ordering::SeqCst);
    if !over {
        let found = crate::appwindow::windows::buttons::describe((x, y));
        crate::appwindow::log::note_as("atravessar ficheiros", &format!("no ponto do clique está {found}, não a janela própria"));
    }
    over
}

/// O botão principal, em código evdev: com os botões trocados é o direito do aparelho.
pub fn primary() -> u16 {
    // SAFETY: só uma pergunta.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    crate::input::keys::LEFT_BUTTON + u16::from(swapped)
}

/// Com `panic = "abort"` nada se larga sozinho: um arrasto a meio deixava o botão premido.
pub(super) fn release_on_panic() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if WINDOW.load(Ordering::SeqCst) != 0 {
                pointer::release();
            }
            before(info);
        }));
    });
}

pub fn prepare(files: Vec<PathBuf>) -> impl Future<Output = bool> + Send + 'static {
    release_on_panic();
    let (ready, told) = oneshot::channel();
    std::thread::spawn(move || {
        // SAFETY: este fio é só deste arrasto, e desliga o OLE antes de acabar.
        if unsafe { OleInitialize(None) }.is_err() {
            return;
        }
        if let Err(problem) = source::offer(&files, pointer::position(), ready) {
            eprintln!("atravessar o arrasto: {problem}");
        }
        publish(0);
        // SAFETY: ligado acima.
        unsafe { OleUninitialize() };
    });
    async move { told.await.unwrap_or(false) }
}
