//! Corre como SYSTEM na secretária do UAC ou do bloqueio, ou na da pessoa à espera de uma janela de
//! administrador. Só injeta o que um controlador autorizado assinou, e só enquanto `Mode::may_inject`
//! o permitir. Vive o tempo de uma sessão; o serviço lança o seguinte.
use std::time::{Duration, Instant};

use bindnet_uac::{Gesture, Mode};

use super::system::own_session;
use super::{Result, inject, log, observe, registry};

mod serve;
mod unlock;
mod view;

use serve::serve;
pub use unlock::unlock;
pub use view::LARGEST;

/// Quanto dura a sessão depois de a janela de administrador sair do foco e de debaixo do cursor.
const LINGER: Duration = Duration::from_secs(1);

fn session() -> u32 {
    own_session().unwrap_or_default()
}

/// O `consent.exe` e o bloqueio chegam um pouco antes de a secretária mudar.
fn settle(allowed: impl Fn() -> bool) {
    let asked = Instant::now();
    while !allowed() && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Um UAC, o do processo `consent`. `again`: este pedido já teve um ajudante, que um bloqueio fechou.
pub fn prompt(consent: u32, again: bool) -> Result {
    let session = session();
    observe::true_pixels();
    let started = Instant::now();
    let held = observe::Held::open(session, consent).ok_or("não se confirmou o pedido")?;
    let allowed = move || held.allowed();
    let authorized = registry::controllers();
    settle(allowed);
    if authorized.is_empty() && registry::viewers().is_empty() || !allowed() {
        return Ok(());
    }
    let seen = view::start(session, consent, started, again);
    let edge = serve(
        session,
        Mode::Prompt,
        authorized,
        move |gesture: &Gesture| !view::busy() && held.takes(gesture),
        move || {
            let there = held.alive(100);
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
        while held.alive(100) && started.elapsed() < Mode::Prompt.life() {}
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
    inject::local::share(session, true);
    let (given, mut checked, mut same) = (authorized.clone(), Instant::now(), true);
    let any = move |_: &Gesture| allowed();
    serve(session, Mode::Lock, authorized, any, move || {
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
    let any = move |_: &Gesture| allowed();
    serve(session, Mode::Window, registry::windows(), any, move || {
        std::thread::sleep(Duration::from_millis(15));
        inject::keep(allowed);
        if observe::administrator() || inject::holding() {
            seen = Instant::now();
        }
        // Um UAC ou o bloqueio acabam já com ela.
        allowed() && seen.elapsed() < LINGER && !registry::windows().is_empty()
    })
}
