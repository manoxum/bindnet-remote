//! O arrasto verdadeiro da fase 2: a mesma origem do ensaio, mas quem carrega, anda e larga é o nó
//! que controla. Cada um no seu fio, que fica no ciclo do OLE até o arrasto acabar.
use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::oneshot;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HWND_TOPMOST, SM_SWAPBUTTON, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WindowFromPoint,
};

use super::{pointer, source};

/// A janela da origem que está à espera do botão.
static WINDOW: AtomicUsize = AtomicUsize::new(0);

pub fn publish(window: usize) {
    WINDOW.store(window, Ordering::SeqCst);
}

/// Perguntado mesmo antes de carregar: o cursor está por cima da nossa janela?
pub fn still_over() -> bool {
    let window = WINDOW.load(Ordering::SeqCst);
    window != 0 && settle(window as HWND)
}

/// Põe a nossa janela à frente e debaixo do ponteiro, tentando outra vez: o ponteiro pode ter
/// andado, ou outra janela ter passado para cima. Falhando, diz o que lá está.
pub(super) fn settle(window: HWND) -> bool {
    let mut at = pointer::position();
    for _ in 0..5 {
        // SAFETY: só uma pergunta.
        if unsafe { WindowFromPoint(POINT { x: at.0, y: at.1 }) } == window {
            return true;
        }
        at = pointer::position();
        // SAFETY: a janela é deste processo, e o fio dela está a atender mensagens ou ainda não começou.
        unsafe { SetWindowPos(window, HWND_TOPMOST, at.0 - 40, at.1 - 40, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let found = crate::appwindow::windows::buttons::describe(at);
    crate::appwindow::log::note_as("atravessar ficheiros", &format!("no ponto do clique continua {found}, não a janela própria"));
    false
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
