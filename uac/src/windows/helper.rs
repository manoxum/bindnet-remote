//! Corre como SYSTEM na secretária do UAC ou do bloqueio, ou na da pessoa à espera de uma janela de
//! administrador. Só injeta o que um controlador autorizado assinou, e só enquanto `Mode::may_inject`
//! o permitir. Vive o tempo de uma sessão; o serviço lança o seguinte.
use std::time::{Duration, Instant};

use bindnet_uac::Mode;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::{Result, inject, log, observe, registry};

mod serve;
mod view;

use serve::serve;
pub use view::LARGEST;

/// Quanto dura a sessão depois de a janela de administrador sair do foco e de debaixo do cursor.
const LINGER: Duration = Duration::from_secs(1);

fn session() -> u32 {
    let mut session = 0;
    // SAFETY: a sessão deste processo.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    session
}

/// O `consent.exe` e o bloqueio chegam um pouco antes de a secretária mudar.
fn settle(allowed: impl Fn() -> bool) {
    let asked = Instant::now();
    while !allowed() && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Um UAC, o do processo `consent`.
pub fn prompt(consent: u32) -> Result {
    let session = session();
    observe::true_pixels();
    let allowed = move || Mode::Prompt.may_inject(observe::desktop(session, Some(consent)));
    let (authorized, started) = (registry::controllers(), Instant::now());
    settle(allowed);
    if authorized.is_empty() && registry::viewers().is_empty() || !allowed() {
        return Ok(());
    }
    let seen = view::start(session, consent, started);
    let edge = serve(
        session,
        Mode::Prompt,
        authorized,
        move || !view::busy() && allowed(),
        move || {
            std::thread::sleep(Duration::from_millis(100));
            let there = observe::consent(session) == Some(consent);
            if !there {
                view::farewell();
            }
            there
        },
    );
    // O canal da borda pode acabar antes do pedido, por erro ou por sair quem lá mexia: quem vê continua.
    if seen {
        if let Err(problem) = &edge {
            log::line(&format!("borda: {problem}"));
        }
        while observe::consent(session) == Some(consent) && started.elapsed() < Mode::Prompt.life() {
            std::thread::sleep(Duration::from_millis(100));
        }
        view::farewell();
    }
    edge
}

/// O ecrã de bloqueio, até a sessão ser desbloqueada.
pub fn lock() -> Result {
    let session = session();
    observe::true_pixels();
    let allowed = move || Mode::Lock.may_inject(observe::lock_screen(session));
    settle(allowed);
    let authorized = registry::locks();
    if authorized.is_empty() || !allowed() {
        return Ok(());
    }
    let (given, mut checked, mut same) = (authorized.clone(), Instant::now(), true);
    serve(session, Mode::Lock, authorized, allowed, move || {
        std::thread::sleep(Duration::from_millis(15));
        inject::keep(allowed);
        // A lista muda só à mão: lê-se de segundo a segundo. Mudada, sai e entra outro com a nova.
        if checked.elapsed() >= Duration::from_secs(1) {
            (checked, same) = (Instant::now(), registry::locks() == given);
        }
        same && observe::still_locked(session)
    })
}

/// A próxima janela de administrador em foco ou debaixo do cursor.
pub fn windows() -> Result {
    let session = session();
    observe::true_pixels();
    let allowed = move || Mode::Window.may_inject(observe::desktop(session, None));
    // Com um botão premido há um arrasto a meio: não se lhe pega.
    while !(allowed() && observe::administrator() && !observe::dragging()) {
        if registry::windows().is_empty() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let mut seen = Instant::now();
    serve(session, Mode::Window, registry::windows(), allowed, move || {
        std::thread::sleep(Duration::from_millis(15));
        inject::keep(allowed);
        if observe::administrator() || inject::holding() {
            seen = Instant::now();
        }
        // Um UAC ou o bloqueio acabam já com ela.
        allowed() && seen.elapsed() < LINGER && !registry::windows().is_empty()
    })
}
