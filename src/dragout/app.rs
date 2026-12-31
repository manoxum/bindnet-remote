//! Windows: o arrasto verdadeiro para a aplicação em cima da qual se largou a referência. Só se
//! carrega em cima de uma janela nossa, no sítio onde se largou; o botão solta-se sempre.
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::oneshot;
use windows::Win32::Foundation::HWND as ShellWindow;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, IDropSource, OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::SHDoDragDrop;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{live, pointer, source};
use crate::dropzone::{self, Aim};

/// O ponteiro pode ter-se mexido um pouco enquanto os ficheiros chegavam.
const NEAR: i32 = 32;

fn down(key: u16) -> bool {
    // SAFETY: só uma pergunta.
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

fn root_at((x, y): (i32, i32)) -> HWND {
    // SAFETY: só perguntas.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) }
}

/// Porque é que não se arrasta agora.
fn refusal(aim: &Aim) -> Option<&'static str> {
    // SAFETY: o que se abre fecha-se; com o ecrã bloqueado ou seguro não abre.
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP) };
    if desktop.is_null() {
        return Some("ecrã bloqueado ou seguro: não se arrasta");
    }
    // SAFETY: aberto acima.
    unsafe { CloseDesktop(desktop) };
    let (x, y) = pointer::position();
    let window = aim.window as usize as HWND;
    match () {
        _ if down(VK_LBUTTON) || down(VK_RBUTTON) => Some("há um botão do rato premido: não se arrasta"),
        _ if (x - aim.x).abs() > NEAR || (y - aim.y).abs() > NEAR => Some("o ponteiro já saiu do sítio onde se largou"),
        _ if root_at((aim.x, aim.y)) != window => Some("a janela onde se largou já não está nesse sítio"),
        _ if crate::appwindow::windows::out_of_reach(window) => Some("janela de administrador: não se arrasta para ela"),
        _ => None,
    }
}

/// Deixa o ponteiro passar através da nossa janela: quem recebe é o que está por baixo.
fn let_through(window: HWND) {
    // SAFETY: a janela é deste processo; o fio dela está a atender mensagens no ciclo do OLE.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE);
        SetWindowLongW(window, GWL_EXSTYLE, style | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32);
        SetLayeredWindowAttributes(window, 0, 0, LWA_ALPHA);
    }
}

/// Leva o arrasto até à aplicação e larga; com o Escape, ou se o sítio mudou, cancela antes.
fn carry(window: usize, aim: Aim) -> std::thread::JoinHandle<bool> {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let_through(window as HWND);
        let mut escaped = false;
        for nudge in [1, 0, 1, 0] {
            pointer::move_to((aim.x + nudge, aim.y));
            std::thread::sleep(Duration::from_millis(80));
            escaped |= down(VK_ESCAPE);
        }
        let (x, y) = pointer::position();
        let there = (x - aim.x).abs() <= NEAR && (y - aim.y).abs() <= NEAR && root_at((x, y)) == aim.window as usize as HWND;
        let good = there && !escaped;
        if !good {
            dropzone::cancel_drag();
            std::thread::sleep(Duration::from_millis(100));
        }
        pointer::release();
        pointer::move_to((aim.x, aim.y));
        good
    })
}

fn run(files: &[PathBuf], aim: Aim) -> Result<(), &'static str> {
    if let Some(why) = refusal(&aim) {
        return Err(why);
    }
    let data = source::data_of(files).map_err(|_| "o sistema não deu os dados dos ficheiros")?;
    pointer::move_to((aim.x, aim.y));
    let window = source::own_window((aim.x, aim.y)).map_err(|_| "a janela do arrasto não se criou")?;
    live::publish(window as usize);
    let dropped = (|| {
        if !live::still_over() {
            return Err("a janela do arrasto não ficou debaixo do ponteiro: não se carrega em nada");
        }
        let held = pointer::Held::press().ok_or("o Windows recusou o botão injetado")?;
        if !source::clicked(window) {
            return Err("o botão injetado não chegou à janela do arrasto");
        }
        let mover = carry(window as usize, aim);
        // SAFETY: janela e objeto vivos até ao fim da chamada; só se move o que já era daqui.
        let allowed = allowed(&files);
        let ended = unsafe { SHDoDragDrop(Some(ShellWindow(window)), &data, None::<&IDropSource>, allowed) };
        let good = mover.join().unwrap_or(false);
        drop(held);
        match ended {
            // Um mover feito pelo próprio Explorador acaba com o efeito 0.
            Ok(effect) if good && (effect == DROPEFFECT_COPY || allowed != DROPEFFECT_COPY) => Ok(()),
            _ => Err("a aplicação não aceitou os ficheiros, ou o arrasto foi cancelado: ficam nas Transferências"),
        }
    })();
    live::publish(0);
    // SAFETY: criada acima.
    unsafe { DestroyWindow(window) };
    dropped
}

pub fn deliver(files: Vec<PathBuf>, aim: Aim) -> impl Future<Output = Result<(), &'static str>> + Send + 'static {
    live::release_on_panic();
    let (done, told) = oneshot::channel();
    std::thread::spawn(move || {
        // SAFETY: este fio é só deste arrasto, e desliga o OLE antes de acabar.
        let result = if unsafe { OleInitialize(None) }.is_err() {
            Err("o OLE não ligou")
        } else {
            let result = run(&files, aim);
            // SAFETY: ligado acima.
            unsafe { OleUninitialize() };
            result
        };
        let _ = done.send(result);
    });
    async move { told.await.unwrap_or(Err("o arrasto acabou sem resposta")) }
}

/// Os ficheiros desta pessoa podem ser movidos; os recebidos só se copiam.
pub(super) fn allowed(files: &[std::path::PathBuf]) -> DROPEFFECT {
    if crate::clipboard::files::store::own(files) { DROPEFFECT_COPY | DROPEFFECT_MOVE } else { DROPEFFECT_COPY }
}

/// Para o próximo ensaio: o que se permitiu e o que o destino fez (1 copiou, 2 moveu, 0 nada, ou
/// moveu-os ele próprio).
pub(super) fn ended(allowed: DROPEFFECT, effect: DROPEFFECT) {
    crate::appwindow::log::note_as("borda", &format!("arrasto começado aqui acabou: permitido {}, efeito {}", allowed.0, effect.0));
}
