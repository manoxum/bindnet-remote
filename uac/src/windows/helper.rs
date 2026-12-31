//! Corre como SYSTEM na secretária do UAC, ou na da pessoa à espera de uma janela de administrador.
//! Só injeta o que um controlador autorizado assinou, e só enquanto `Mode::may_inject` o permitir.
//! Vive o tempo de uma sessão; o serviço lança o seguinte.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bindnet_uac::{GESTURE_SIZE, Helper, Mode, PublicKey, Refused, fingerprint};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::pipe::Pipe;
use super::{Result, inject, log, observe, registry};

/// Quanto dura a sessão depois de a janela de administrador sair do foco e de debaixo do cursor.
const LINGER: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Count {
    accepted: AtomicU32,
    refused: AtomicU32,
    closed: AtomicBool,
}

impl Count {
    /// Com um UAC ou o bloqueio à frente, o que estava premido na secretária da pessoa só se larga
    /// quando ela voltar: espera-se por isso.
    fn close(&self, mode: Mode) {
        let (started, patience) = (Instant::now(), Duration::from_secs(if mode == Mode::Window { 600 } else { 0 }));
        while !inject::release(true) && started.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(30));
        }
        let (accepted, refused) = (self.accepted.load(Ordering::SeqCst), self.refused.load(Ordering::SeqCst));
        if !self.closed.swap(true, Ordering::SeqCst) && accepted + refused > 0 {
            log::line(&format!("fechado: {accepted} gestos aceites, {refused} recusados"));
        }
    }
}

fn session() -> u32 {
    let mut session = 0;
    // SAFETY: a sessão deste processo.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    session
}

/// Um UAC, o do processo `consent`.
pub fn prompt(consent: u32) -> Result {
    let session = session();
    let allowed = move || Mode::Prompt.may_inject(observe::desktop(session, Some(consent)));
    let authorized = registry::controllers();
    // O `consent.exe` arranca um pouco antes de a secretária mudar.
    let asked = Instant::now();
    while !allowed() && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if authorized.is_empty() || !allowed() {
        return Ok(());
    }
    serve(session, Mode::Prompt, authorized, allowed, move || {
        std::thread::sleep(Duration::from_millis(100));
        observe::consent(session) == Some(consent)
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
        inject::keep();
        if observe::administrator() || inject::holding() {
            seen = Instant::now();
        }
        // Um UAC ou o bloqueio acabam já com ela.
        allowed() && seen.elapsed() < LINGER && !registry::windows().is_empty()
    })
}

fn serve(session: u32, mode: Mode, authorized: Vec<PublicKey>, allowed: impl Fn() -> bool, wanted: impl FnMut() -> bool + Send + 'static) -> Result {
    let pipe = Pipe::create(session, mode)?;
    let count = Arc::new(Count::default());
    watch(mode, wanted, count.clone());
    pipe.wait()?;
    let (mut helper, challenge) = Helper::start(mode, authorized.clone(), Instant::now()).ok_or("sem números ao acaso")?;
    pipe.write(&challenge)?;
    // Um byte a mais, para uma mensagem maior não passar por uma certa.
    let mut buffer = [0; GESTURE_SIZE + 1];
    let mut known = false;
    while let Some(message) = pipe.read(&mut buffer) {
        match helper.gesture(message, Instant::now()) {
            Ok(gesture) if allowed() && inject::act(mode, gesture) => _ = count.accepted.fetch_add(1, Ordering::SeqCst),
            Ok(_) => _ = count.refused.fetch_add(1, Ordering::SeqCst),
            // Perdeu-se um gesto (troca de canal) ou alguém o reteve: nova sessão, no mesmo canal.
            Err(Refused::Gap) => {
                inject::release(false);
                let (next, challenge) = Helper::start(mode, authorized.clone(), Instant::now()).ok_or("sem números ao acaso")?;
                helper = next;
                pipe.write(&challenge)?;
            }
            Err(why) => {
                if count.refused.fetch_add(1, Ordering::SeqCst) < 4 {
                    log::line(&format!("gesto recusado: {why:?}"));
                }
            }
        }
        if let (false, Some(key)) = (known, helper.controller()) {
            known = true;
            let what = if mode == Mode::Prompt { "um UAC" } else { "janelas de administrador" };
            log::line(&format!("a controlar {what}: {}", fingerprint(&key)));
        }
        match helper.alive(Instant::now()) {
            Ok(()) => {}
            // Sair com erro faz o serviço esperar antes de lançar outro.
            Err(Refused::Closed) => {
                count.close(mode);
                return Err("demasiadas mensagens erradas no canal".into());
            }
            Err(_) => break,
        }
    }
    count.close(mode);
    Ok(())
}

/// Sai quando deixa de ser preciso, mesmo parado à espera de uma mensagem. `wanted` marca o ritmo.
fn watch(mode: Mode, mut wanted: impl FnMut() -> bool + Send + 'static, count: Arc<Count>) {
    std::thread::spawn(move || {
        let started = Instant::now();
        while wanted() && started.elapsed() < mode.life() {}
        count.close(mode);
        std::process::exit(0);
    });
}
