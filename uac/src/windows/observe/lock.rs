//! A sessão está bloqueada? Só conta o que o Windows diz com certeza; na dúvida, não.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bindnet_uac::Desktop;

use super::consent::asking;
use super::{receiving, session_flags};

/// WTS_SESSIONSTATE_LOCK (Windows 8 ou mais recente; no 7 os valores vinham trocados).
const LOCKED: i32 = 0;

/// O que se viu há menos de 50 ms: bloqueada, e com algum pedido de autorização. Perguntá-lo a cada
/// movimento do rato atrasava-o; a secretária, essa, confere-se sempre.
fn lately(session: u32) -> (bool, bool) {
    static SEEN: Mutex<Option<(Instant, bool, bool)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *seen {
        Some((at, locked, asked)) if at.elapsed() < Duration::from_millis(50) => (locked, asked),
        _ => {
            let (locked, asked) = (locked(session), asking(session));
            *seen = Some((Instant::now(), locked, asked));
            (locked, asked)
        }
    }
}

pub fn locked(session: u32) -> bool {
    session_flags(session) == Some(LOCKED)
}

/// Para o ajudante saber quando sair: só o estado da sessão (sem percorrer os processos), e visto há
/// menos de 200 ms.
pub fn still_locked(session: u32) -> bool {
    static SEEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *seen {
        Some((at, still)) if at.elapsed() < Duration::from_millis(200) => still,
        _ => {
            let still = locked(session);
            *seen = Some((Instant::now(), still));
            still
        }
    }
}

/// O que conta para `Mode::Lock`.
pub fn lock_screen(session: u32) -> Desktop {
    let (locked, consent) = lately(session);
    Desktop { secure: receiving().eq_ignore_ascii_case("Winlogon"), consent, locked, ..Desktop::default() }
}

/// O mesmo, perguntado agora: antes de escrever um PIN não serve o que se viu há pouco.
pub fn lock_screen_now(session: u32) -> Desktop {
    Desktop { secure: receiving().eq_ignore_ascii_case("Winlogon"), consent: asking(session), locked: locked(session), ..Desktop::default() }
}
