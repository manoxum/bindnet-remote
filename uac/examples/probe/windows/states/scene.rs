//! O que se vê de cada vez, e uma linha por cada coisa que muda. Nunca títulos: só nomes de ficheiro, classes e números.
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};

use super::cover;
use crate::windows::capture::desktop;
use crate::windows::report::line;
use crate::windows::{consent, window};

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
pub struct Told(Vec<(&'static str, String)>);

impl Told {
    pub fn tell(&mut self, what: &'static str, now: String) {
        match self.0.iter_mut().find(|(name, _)| *name == what) {
            Some((_, before)) if *before == now => return,
            Some((_, before)) => before.clone_from(&now),
            None => self.0.push((what, now.clone())),
        }
        line(&format!("{what}: {now}"));
    }
}

pub struct Scene {
    session: u32,
    pub told: Told,
    /// Os pedidos que nasceram depois de se começar a olhar.
    pub seen: Vec<u32>,
    before: Vec<u32>,
    known: Vec<u32>,
    turn: Instant,
    second: Instant,
    reads: u32,
    gap: Duration,
}

pub struct Now {
    /// A secretária segura recebe o teclado.
    pub safe: bool,
    pub locked: bool,
    /// De certeza.
    pub unlocked: bool,
    pub asking: bool,
}

impl Scene {
    pub fn new(session: u32, what: &str) -> Self {
        line(&format!("{what}, na sessão {session}"));
        // Para pôr na mesma régua as horas do guião.
        line(&format!("relógio: {}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis())));
        let (known, now) = (consent::all(session).into_iter().map(|(pid, _)| pid).collect(), Instant::now());
        // O que instalou a medição pode ainda estar a fechar-se: não conta.
        let before = consent::named(session);
        Self { session, told: Told::default(), seen: vec![], before, known, turn: now, second: now, reads: 0, gap: Duration::ZERO }
    }

    pub fn look(&mut self) -> Now {
        self.rate();
        let (running, flags, receiving) = (consent::all(self.session), lock(self.session), desktop());
        let named = |name: &str| running.iter().filter(|(_, its)| its.eq_ignore_ascii_case(name)).map(|(pid, _)| *pid).collect::<Vec<_>>();
        let (asking, menu) = (named("consent.exe"), named("LogonUI.exe"));
        let safe = receiving.eq_ignore_ascii_case("Winlogon");
        self.told.tell("pedidos", format!("{asking:?}"));
        self.told.tell("secretária", receiving);
        self.told.tell(
            "bloqueio",
            match flags {
                Some(0) => "bloqueada".into(),
                Some(1) => "desbloqueada".into(),
                other => format!("não se sabe ({other:?})"),
            },
        );
        self.told.tell("ecrã do Windows (LogonUI)", format!("{menu:?}"));
        for (pid, name) in running.iter().filter(|(pid, _)| !self.known.contains(pid)) {
            line(&format!("processo novo: {name} {pid}"));
        }
        self.known = running.iter().map(|(pid, _)| *pid).collect();
        if safe {
            let name = |pid: u32| running.iter().find(|(its, _)| *its == pid).map_or("?", |(_, name)| name.as_str()).to_owned();
            self.told.tell("janelas", window::shown().iter().map(|one| window::full(one, &name(one.pid))).collect::<Vec<_>>().join(" | "));
            cover::tell(&mut self.told, self.session, flags == Some(1), !menu.is_empty(), &name);
        } else {
            self.told.tell("captaria", "não (secretária da pessoa)".into());
        }
        for pid in &asking {
            if !self.seen.contains(pid) && !self.before.contains(pid) {
                self.seen.push(*pid);
                line(&format!("pedido novo: {pid}"));
            }
        }
        Now { safe, locked: flags == Some(0), unlocked: flags == Some(1), asking: !asking.is_empty() }
    }

    /// Prova de que se esteve sempre a olhar, também quando nada muda.
    fn rate(&mut self) {
        let now = Instant::now();
        self.reads += 1;
        self.gap = self.gap.max(now - self.turn);
        self.turn = now;
        if now - self.second >= Duration::from_secs(1) {
            line(&format!("leituras: {}, maior pausa {} ms", self.reads, self.gap.as_millis()));
            (self.second, self.reads, self.gap) = (now, 0, Duration::ZERO);
        }
    }

    pub fn rest(&self) {
        std::thread::sleep(PACE.saturating_sub(self.turn.elapsed()));
    }
}
