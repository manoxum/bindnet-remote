//! Vive o tempo de um UAC, como SYSTEM na secretária dele. Só injeta o que um controlador
//! autorizado assinou, e só enquanto `may_inject` o permitir.
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bindnet_uac::{GESTURE_SIZE, Helper, SESSION_LIFE, fingerprint, may_inject};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::pipe::Pipe;
use super::{Result, inject, log, observe, registry};

#[derive(Default)]
struct Count {
    accepted: AtomicU32,
    refused: AtomicU32,
}

impl Count {
    fn close(&self) {
        inject::release();
        log::line(&format!("UAC fechado: {} gestos aceites, {} recusados", self.accepted.load(Ordering::SeqCst), self.refused.load(Ordering::SeqCst)));
    }
}

pub fn run(consent: u32) -> Result {
    let mut session = 0;
    // SAFETY: a sessão deste processo.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    let authorized = registry::controllers();
    // O `consent.exe` arranca um pouco antes de a secretária mudar.
    let asked = Instant::now();
    while !may_inject(observe::desktop(session, consent)) && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if authorized.is_empty() || !may_inject(observe::desktop(session, consent)) {
        return Ok(());
    }
    let pipe = Pipe::create(session)?;
    let count = Arc::new(Count::default());
    watch(session, consent, count.clone());
    pipe.wait()?;
    let (mut helper, challenge) = Helper::start(authorized, Instant::now()).ok_or("sem números ao acaso")?;
    pipe.write(&challenge)?;
    log::line("UAC aberto: agente ligado");
    // Um byte a mais, para uma mensagem maior não passar por uma certa.
    let mut buffer = [0; GESTURE_SIZE + 1];
    let mut known = false;
    while let Some(message) = pipe.read(&mut buffer) {
        match helper.gesture(message, Instant::now()) {
            Ok(gesture) if may_inject(observe::desktop(session, consent)) => {
                inject::act(gesture);
                count.accepted.fetch_add(1, Ordering::SeqCst);
            }
            Ok(_) => _ = count.refused.fetch_add(1, Ordering::SeqCst),
            Err(why) => {
                if count.refused.fetch_add(1, Ordering::SeqCst) < 4 {
                    log::line(&format!("gesto recusado: {why:?}"));
                }
            }
        }
        if let (false, Some(key)) = (known, helper.controller()) {
            known = true;
            log::line(&format!("a controlar: {}", fingerprint(&key)));
        }
        if helper.alive(Instant::now()).is_err() {
            break;
        }
    }
    count.close();
    Ok(())
}

/// Sai quando o UAC sai, mesmo parado à espera de uma mensagem.
fn watch(session: u32, consent: u32, count: Arc<Count>) {
    std::thread::spawn(move || {
        let started = Instant::now();
        while observe::consent(session) == Some(consent) && started.elapsed() < SESSION_LIFE {
            std::thread::sleep(Duration::from_millis(100));
        }
        count.close();
        std::process::exit(0);
    });
}
