//! `probe states`, como SYSTEM: por que estados passa o Windows durante um pedido. Não capta nenhuma imagem: só
//! diz que pedidos há, que janela está em foco, se o ecrã do Windows (Ctrl+Alt+Del ou bloqueio) corre, se a secretária é a segura e se a sessão está bloqueada.
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};

use super::capture::{prepare, secure};
use super::report::line;
use super::{Result, consent, window};

/// A pessoa lê e carrega ao seu ritmo.
const WAIT: Duration = Duration::from_secs(180);
const LONGEST: Duration = Duration::from_secs(420);
/// Pelo menos um pedido para o Ctrl+Alt+Del e outro para o bloqueio; quantos se abriram, di-lo o guião.
const PROMPTS: usize = 2;
/// Vistos os dois e o bloqueio, sem pedidos durante isto, acabou.
const QUIET: Duration = Duration::from_secs(5);
/// Sem ter visto o bloqueio: um dos pedidos pode ser de outro programa, e a pessoa ainda ir a meio.
const PATIENCE: Duration = Duration::from_secs(60);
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
    let clock = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis());
    // Para pôr na mesma régua a hora a que o guião pediu o bloqueio.
    line(&format!("relógio: {clock}"));
    let (mut told, mut seen, mut last) = (Told::default(), Vec::<u32>::new(), Instant::now());
    // O que instalou a medição pode ainda estar a fechar-se: não conta.
    let (before, mut locked) = (consent::named(session), false);
    let mut known: Vec<u32> = consent::all(session).into_iter().map(|(pid, _)| pid).collect();
    let started = Instant::now();
    let (mut second, mut reads, mut gap, mut before_this) = (started, 0u32, Duration::ZERO, started);
    loop {
        let turn = Instant::now();
        reads += 1;
        gap = gap.max(turn - before_this);
        before_this = turn;
        // Prova de que se esteve sempre a olhar, também quando nada muda.
        if turn - second >= Duration::from_secs(1) {
            line(&format!("leituras: {reads}, maior pausa {} ms", gap.as_millis()));
            (second, reads, gap) = (turn, 0, Duration::ZERO);
        }
        let (running, flags, safe) = (consent::all(session), lock(session), secure());
        let named = |name: &str| running.iter().filter(|(_, its)| its.eq_ignore_ascii_case(name)).map(|(pid, _)| *pid).collect::<Vec<_>>();
        let asking = named("consent.exe");
        told.tell("pedidos", format!("{asking:?}"));
        told.tell("secretária segura", safe.to_string());
        told.tell(
            "bloqueio",
            match flags {
                Some(0) => "bloqueada".into(),
                Some(1) => "desbloqueada".into(),
                other => format!("não se sabe ({other:?})"),
            },
        );
        told.tell(
            "em foco",
            window::asking(session).map_or_else(|why| format!("não é o pedido ({why})"), |window| format!("é o pedido: {}", window::summary(&window))),
        );
        told.tell("ecrã do Windows (LogonUI)", format!("{:?}", named("LogonUI.exe")));
        // Se outro programa desenhar um ecrã por cima do pedido, é aqui que se vê qual. Só nomes de ficheiro e classes.
        if safe {
            for (pid, name) in running.iter().filter(|(pid, _)| !known.contains(pid)) {
                line(&format!("processo novo com a secretária segura: {name} {pid}"));
            }
            told.tell("janelas", window::shown().iter().map(window::summary).collect::<Vec<_>>().join(" | "));
        }
        known = running.iter().map(|(pid, _)| *pid).collect();
        locked |= flags == Some(0);
        if !asking.is_empty() || flags != Some(1) {
            last = turn;
        }
        for pid in asking {
            if !seen.contains(&pid) && !before.contains(&pid) {
                seen.push(pid);
            }
        }
        if seen.is_empty() && started.elapsed() > WAIT {
            line("não apareceu nenhum pedido a tempo");
            break;
        }
        if started.elapsed() > LONGEST {
            line("passou o tempo todo: acaba aqui");
            break;
        }
        if seen.len() >= PROMPTS && last.elapsed() > if locked { QUIET } else { PATIENCE } {
            break;
        }
        std::thread::sleep(PACE.saturating_sub(turn.elapsed()));
    }
    line(&format!("pedidos contados: {}", seen.len()));
    line("fim");
    Ok(())
}
