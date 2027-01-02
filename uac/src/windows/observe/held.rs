//! O pedido a que se responde pela borda, seguro por um identificador aberto: enquanto o estiver, o número do processo não
//! passa para outro, e saber se ele ainda existe não obriga a percorrer os processos.
use bindnet_uac::{Aim, Gesture, Mode};
use windows_sys::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::consent::verified;
use super::{aimed, desktop, lately_unlocked, receiving};
use crate::windows::system::Handle;

#[derive(Clone, Copy)]
pub struct Held {
    session: u32,
    pid: u32,
    /// Um identificador serve em qualquer fio. Fica aberto até o ajudante sair.
    process: usize,
}

impl Held {
    /// Só um `consent.exe` verdadeiro, conferido já com o identificador aberto.
    pub fn open(session: u32, pid: u32) -> Option<Self> {
        let held = Self::hold(session, pid)?;
        if !verified(pid, session) {
            drop(Handle(held.process as HANDLE));
            return None;
        }
        Some(held)
    }

    fn hold(session: u32, pid: u32) -> Option<Self> {
        // SAFETY: só números; quem chama fica com o identificador.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
        (!process.is_null()).then_some(Self { session, pid, process: process as usize })
    }

    /// Espera até `millis` pelo fim dele; `true`: continua.
    pub fn alive(self, millis: u32) -> bool {
        // SAFETY: o identificador está aberto.
        unsafe { WaitForSingleObject(self.process as HANDLE, millis) == WAIT_TIMEOUT }
    }

    /// Tudo perguntado agora, também se é este o pedido da sessão.
    pub fn allowed(self) -> bool {
        self.alive(0) && Mode::Prompt.may_inject(desktop(self.session, Some(self.pid)))
    }

    /// Mexer o rato e largar não respondem a nada, e são quase todos os gestos: confere-se o que custa pouco. O que
    /// prime confere tudo, e o alvo em último, colado ao gesto.
    pub fn takes(self, gesture: &Gesture) -> bool {
        match gesture.aim() {
            Aim::Nowhere => self.alive(0) && receiving().eq_ignore_ascii_case("Winlogon") && lately_unlocked(self.session),
            Aim::Focus | Aim::Pointer => self.allowed() && aimed(self.pid, gesture),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

    use super::*;

    /// Só lê: nem mexe no rato nem abre janelas.
    #[test]
    fn only_a_real_prompt_is_held_and_moving_is_cheap() {
        let (mut session, own) = (0, std::process::id());
        // SAFETY: a sessão deste processo.
        unsafe { ProcessIdToSessionId(own, &mut session) };
        assert!(Held::open(session, own).is_none(), "não é um pedido");
        let held = Held::hold(session, own).unwrap();
        assert!(held.alive(0));
        // Sem um UAC à frente, nada passa.
        for gesture in [Gesture::Move(1, 1), Gesture::Button(0, false), Gesture::Button(0, true)] {
            assert!(!held.takes(&gesture), "{gesture:?}");
        }
        let time = |what: &str, ask: &dyn Fn()| {
            let mut all: Vec<Duration> = (0..300)
                .map(|_| {
                    let started = Instant::now();
                    ask();
                    started.elapsed()
                })
                .collect();
            all.sort();
            println!("{what}: metade até {:?}, 95 % até {:?}, máximo {:?}", all[150], all[285], all[299]);
        };
        // Tudo o que cada gesto pergunta, sem parar na primeira recusa.
        time("mexer, antes", &|| _ = (desktop(session, Some(own)), aimed(own, &Gesture::Move(1, 1))));
        time("mexer, agora", &|| _ = (held.alive(0), receiving(), lately_unlocked(session)));
        time("premir, antes", &|| _ = (desktop(session, Some(own)), aimed(own, &Gesture::Button(0, true))));
        time("premir, agora", &|| _ = (held.alive(0), desktop(session, Some(own)), aimed(own, &Gesture::Button(0, true))));
    }

    #[test]
    fn what_ended_is_not_alive() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "set /p x="])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let held = Held::hold(0, child.id()).unwrap();
        assert!(held.alive(0));
        drop(child.stdin.take());
        child.wait().unwrap();
        assert!(!held.alive(0), "o identificador diz a verdade mesmo depois de ele sair");
    }
}
