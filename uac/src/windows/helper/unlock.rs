//! Desbloquear com um PIN escrito em quem projeta. Corre à parte do ajudante da borda, só com a sessão bloqueada. O que se
//! regista é quem pediu e como correu: nunca o PIN, nem quantos algarismos tinha.
use std::time::{Duration, Instant};

use bindnet_uac::lock::{Attempted, Attempts, Desk, Keeper, Pin, Stage, attempt};
use bindnet_uac::{Mode, PublicKey, fingerprint};
use windows_sys::Win32::Foundation::HANDLE;

use crate::windows::pipe::{Heard, Line, unlock_line};
use crate::windows::registry::{identity, unlock};
use crate::windows::system::event;
use crate::windows::{Result, inject, log, observe};

const PATIENCE: Duration = Duration::from_secs(1);
/// Entre dois pedidos: cada um custa uma assinatura, e vêm de quem não se conhece.
const PACE: Duration = Duration::from_millis(50);

pub fn unlock() -> Result {
    let session = super::session();
    observe::true_pixels();
    super::settle(|| observe::lock_screen_now(session).locked);
    if unlock::unlockers().is_empty() || !observe::locked(session) {
        return Ok(());
    }
    let identity = identity().ok_or("desbloquear: falta a identidade deste computador; volte a ligar")?;
    inject::local::share(session, false);
    let mut line = unlock_line(session)?;
    let stop = event().ok_or("desbloquear: sem acontecimento")?;
    let end = stop.0 as usize;
    std::thread::spawn(move || {
        while observe::still_locked(session) && !unlock::unlockers().is_empty() {
            std::thread::sleep(Duration::from_millis(250));
        }
        // SAFETY: o acontecimento vive até o processo sair.
        unsafe { windows_sys::Win32::System::Threading::SetEvent(end as HANDLE) };
    });
    let mut desk = Desk::new(identity, Here { session });
    serve(&mut line, stop.0, |message| desk.hear(message, Instant::now()));
    // O processo sai a seguir, e o agente ainda pode estar a ler o resultado.
    std::thread::sleep(Duration::from_millis(300));
    // Largado o acontecimento, o outro fio já não lhe pode tocar.
    std::mem::forget(stop);
    Ok(())
}

/// Um agente de cada vez, até a sessão abrir.
fn serve(line: &mut Line, stop: HANDLE, mut hear: impl FnMut(&[u8]) -> Vec<u8>) {
    while let Ok(true) = line.connect(stop) {
        loop {
            match line.read(stop, Duration::from_secs(60)) {
                Heard::Message(message) => {
                    let answer = hear(&message);
                    if !line.write(&[&(answer.len() as u32).to_be_bytes(), &answer[..]].concat(), PATIENCE) {
                        break;
                    }
                    std::thread::sleep(PACE);
                }
                Heard::Nothing => {}
                Heard::Stop => return,
                Heard::Closed => break,
            }
        }
        line.leave();
    }
}

struct Here {
    session: u32,
}

impl Keeper for Here {
    fn authorized(&self) -> Vec<PublicKey> {
        unlock::unlockers()
    }

    fn attempts(&self) -> Attempts {
        unlock::attempts()
    }

    fn change<T>(&mut self, change: impl FnOnce(&mut Attempts) -> T) -> Option<T> {
        unlock::change(change).inspect_err(|problem| log::once(&format!("desbloquear: {problem}"))).ok()
    }

    fn attempt(&mut self, who: &PublicKey, pin: Pin) -> Attempted {
        let started = Instant::now();
        inject::local::restart();
        let done = attempt(&mut Screen { session: self.session, who: *who }, pin);
        log::line(&format!("desbloquear pela projeção: {:?} em {} ms, por {}", done.outcome, started.elapsed().as_millis(), fingerprint(who)));
        done
    }
}

struct Screen {
    session: u32,
    who: PublicKey,
}

impl Stage for Screen {
    /// O menu do Ctrl+Alt+Del também é do `LogonUI.exe`, mas com a sessão desbloqueada: é ela que conta.
    fn waiting(&mut self) -> bool {
        Mode::Lock.may_inject(observe::lock_screen_now(self.session)) && unlock::may_unlock(&self.who) && !inject::pin::modified() && !inject::local::touched()
    }

    fn wake(&mut self) -> bool {
        inject::pin::wake()
    }

    fn write(&mut self, pin: &Pin) -> bool {
        self.waiting() && inject::pin::write(pin)
    }

    fn confirm(&mut self) {
        inject::pin::confirm();
    }

    fn unlocked(&mut self) -> bool {
        observe::unlocked(self.session)
    }

    fn touched(&mut self) -> bool {
        inject::local::touched()
    }

    fn rest(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

#[cfg(test)]
mod tests;
