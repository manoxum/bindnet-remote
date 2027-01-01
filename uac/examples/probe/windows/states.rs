//! `probe states`, como SYSTEM: por que estados passa o Windows durante um pedido. Não capta nenhuma imagem: só
//! diz que pedidos há, que janela está em foco, se a secretária é a segura e se a sessão está bloqueada.
use std::time::{Duration, Instant};

use windows_sys::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};

use super::capture::{prepare, secure};
use super::report::line;
use super::{Result, consent, window};

const WAIT: Duration = Duration::from_secs(60);
const LONGEST: Duration = Duration::from_secs(150);
/// Sem pedidos nem bloqueio durante isto, acabou.
const QUIET: Duration = Duration::from_secs(12);
const PACE: Duration = Duration::from_millis(30);

/// O que o Windows diz do bloqueio: 0 bloqueada, 1 desbloqueada.
fn lock(session: u32) -> Option<i32> {
    let (mut about, mut size) = (std::ptr::null_mut(), 0);
    // SAFETY: o que o Windows devolve lê-se só se tiver o tamanho certo, e liberta-se.
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session, WTSSessionInfoEx, &mut about, &mut size) == 0 {
            return None;
        }
        let known = (size as usize >= size_of::<WTSINFOEXW>()).then(|| about.cast::<WTSINFOEXW>().read_unaligned());
        WTSFreeMemory(about.cast());
        known.filter(|info| info.Level == 1).map(|info| info.Data.WTSInfoExLevel1.SessionFlags)
    }
}

/// Uma linha por cada coisa que muda.
#[derive(Default)]
struct Told(Vec<(&'static str, String)>);

impl Told {
    fn tell(&mut self, what: &'static str, now: String) {
        match self.0.iter_mut().find(|(name, _)| *name == what) {
            Some((_, before)) if *before == now => return,
            Some((_, before)) => before.clone_from(&now),
            None => self.0.push((what, now.clone())),
        }
        line(&format!("{what}: {now}"));
    }
}

pub fn run() -> Result {
    let session = prepare()?;
    line(&format!("à espera do primeiro pedido na sessão {session}"));
    let (mut told, mut first, mut last) = (Told::default(), None::<Instant>, Instant::now());
    let started = Instant::now();
    loop {
        let turn = Instant::now();
        let (asking, flags) = (consent::named(session), lock(session));
        told.tell("pedidos", format!("{asking:?}"));
        told.tell("secretária segura", secure().to_string());
        told.tell(
            "bloqueio",
            match flags {
                Some(0) => "bloqueada".into(),
                Some(1) => "desbloqueada".into(),
                other => format!("não se sabe ({other:?})"),
            },
        );
        told.tell("em foco", window::asking(session).map_or_else(|_| "não é o pedido".into(), |window| format!("é o pedido: {}", window::summary(&window))));
        if !asking.is_empty() || flags != Some(1) {
            last = turn;
        }
        if !asking.is_empty() && first.is_none() {
            first = Some(turn);
        }
        match first {
            None if started.elapsed() > WAIT => {
                line("não apareceu nenhum pedido em 60 s");
                break;
            }
            Some(at) if at.elapsed() > LONGEST || last.elapsed() > QUIET => break,
            _ => {}
        }
        std::thread::sleep(PACE.saturating_sub(turn.elapsed()));
    }
    line("fim");
    Ok(())
}
