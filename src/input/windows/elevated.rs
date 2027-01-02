//! Uma janela de administrador em foco, ou o ecrã seguro, recusa os gestos deste programa e esconde dos
//! ganchos os da pessoa. O Windows não avisa quando recusa: olha-se para o que está em foco. Sem pedir
//! elevação nem `uiAccess`.
use std::time::Duration;

use bindnet_uac::Mode;
use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, HANDLE, HWND};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::input::{Barrier, Input};

mod escape;

pub(super) use escape::{follow, make_way};

const EVERY: Duration = Duration::from_millis(300);
const RECENT: Duration = Duration::from_secs(2);

pub(super) async fn watch(inputs: UnboundedSender<Input>) {
    // Elevado, nada lhe é recusado.
    // SAFETY: o pseudo-identificador do próprio processo não se fecha.
    let own = elevated(unsafe { GetCurrentProcess() }) == Some(true);
    if !own {
        tokio::spawn(super::uac::standing(Mode::Window, inputs.clone()));
    }
    tokio::spawn(super::uac::view::offers(inputs.clone()));
    tokio::spawn(super::uac::unlock::answers(inputs.clone()));
    // Ao bloqueio nenhum programa da pessoa chega, nem elevado.
    tokio::spawn(super::uac::standing(Mode::Lock, inputs.clone()));
    let (mut was, mut tried) = (Barrier::None, false);
    loop {
        tokio::time::sleep(EVERY).await;
        // Um UAC que este computador deixa responder à distância não manda o ponteiro para casa.
        // Procura-se o ajudante do UAC uma vez por cada aparecimento do ecrã seguro (o do bloqueio tem o
        // seu canal, acima).
        let hidden = !own && secure();
        tried &= hidden;
        if hidden && !tried {
            if super::uac::session(&inputs).await {
                // O que foi recusado entretanto não é uma janela de administrador.
                *super::events::REFUSED.lock().unwrap() = None;
                continue;
            }
            tried = true;
        }
        let now = if own { Barrier::None } else { barrier() };
        escape::noted(now);
        if now != Barrier::None && super::capture::lose() && inputs.send(Input::Deactivated).is_err() {
            return;
        }
        if now != was {
            was = now;
            if inputs.send(Input::Blocked(now)).is_err() {
                return;
            }
        }
    }
}

/// O ecrã seguro (UAC, bloqueio) está à frente.
fn secure() -> bool {
    // SAFETY: o que se abre fecha-se.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if !desktop.is_null() {
            CloseDesktop(desktop);
        }
        desktop.is_null()
    }
}

fn barrier() -> Barrier {
    match (secure(), blocked()) {
        (true, _) => {
            // O recusado por causa do ecrã seguro não é, no fim dele, uma janela de administrador.
            *super::events::REFUSED.lock().unwrap() = None;
            Barrier::Secure
        }
        (false, true) => Barrier::Window,
        (false, false) => Barrier::None,
    }
}

/// Uma janela de administrador em foco, ou um gesto recusado há pouco.
fn blocked() -> bool {
    if super::events::REFUSED.lock().unwrap().is_some_and(|at| at.elapsed() < RECENT) {
        return true;
    }
    // SAFETY: chamadas sem ponteiros nossos; o que se abre fecha-se.
    unsafe { above_us(GetForegroundWindow()) }
}

/// A janela é de um processo de administrador.
fn above_us(window: HWND) -> bool {
    // SAFETY: chamadas sem ponteiros nossos; o que se abre fecha-se.
    unsafe {
        let mut process = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut process) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if process.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let found = elevated(process);
        CloseHandle(process);
        found == Some(true)
    }
}

/// Para o registo: um arrasto não passa de um programa comum para um de administrador, nem o contrário.
pub fn level() -> &'static str {
    // SAFETY: o pseudo-identificador do próprio processo não se fecha.
    let own = elevated(unsafe { GetCurrentProcess() }) == Some(true);
    match (own, !own && barrier() != Barrier::None) {
        (true, _) => "este programa corre como administrador",
        (false, true) => "há uma janela de administrador em foco",
        (false, false) => "sem diferença de privilégios à vista",
    }
}

/// `None`: não se soube. Um acesso negado é a resposta: é de quem está acima de nós.
fn elevated(process: HANDLE) -> Option<bool> {
    let mut token = std::ptr::null_mut();
    // SAFETY: `token` e `elevation` são nossos, com o tamanho declarado; o que se abre fecha-se.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return (GetLastError() == ERROR_ACCESS_DENIED).then_some(true);
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0;
        let read = GetTokenInformation(token, TokenElevation, (&raw mut elevation).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut size);
        CloseHandle(token);
        (read != 0).then_some(elevation.TokenIsElevated != 0)
    }
}
