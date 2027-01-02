//! Há um pedido de autorização nesta sessão? Para responder a um, conta só o verdadeiro; para o ecrã
//! bloqueado, qualquer dúvida conta como haver.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{GetTokenInformation, IsWellKnownSid, TOKEN_QUERY, TOKEN_USER, TokenUser, WinLocalSystemSid};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};

use crate::windows::log;
use crate::windows::system::{Handle, from_wide, system_folder};

/// Não se conseguiu saber.
pub struct Unsure;

/// O `consent.exe` verdadeiro (de System32, a correr como SYSTEM) desta sessão.
pub fn consent(session: u32) -> Option<u32> {
    seen(session).ok().flatten()
}

/// Se não há, de certeza, nenhum pedido: `false` só quando se viu tudo e não estava.
pub fn asking(session: u32) -> bool {
    !matches!(seen(session), Ok(None))
}

/// Se este processo é um pedido verdadeiro desta sessão; na dúvida, não.
pub fn verified(pid: u32, session: u32) -> bool {
    let (wanted, mut its) = (path(), 0);
    // SAFETY: só números; o que se abre fecha-se.
    unsafe { ProcessIdToSessionId(pid, &mut its) != 0 && its == session && genuine(pid, &wanted).unwrap_or(false) }
}

/// Corre nesta sessão o ecrã do Ctrl+Alt+Del ou do bloqueio. Basta o nome: a mais, só se deixa de mostrar o pedido.
pub fn logon(session: u32) -> bool {
    static SEEN: Mutex<Option<Instant>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Percorrer os processos custa uns milésimos: enquanto lá estiver, chega duas vezes por segundo. Dizer que não há é
    // sempre visto na hora.
    if seen.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
        return true;
    }
    let there = !matches!(find(session, "LogonUI.exe", |_| Ok(true)), Ok(None));
    *seen = there.then(Instant::now);
    if there {
        log::once("ver na projeção: o ecrã do Ctrl+Alt+Del ou do bloqueio está a correr; não se mostra o pedido");
    }
    there
}

fn path() -> String {
    system_folder().join("consent.exe").to_string_lossy().to_lowercase()
}

fn seen(session: u32) -> Result<Option<u32>, Unsure> {
    let wanted = path();
    // SAFETY: só números; o que se abre fecha-se.
    find(session, "consent.exe", |pid| unsafe { genuine(pid, &wanted) })
}

/// O primeiro processo com esse nome, desta sessão, que passe na conferência.
fn find(session: u32, name: &str, check: impl Fn(u32) -> Result<bool, Unsure>) -> Result<Option<u32>, Unsure> {
    let mut unsure = false;
    // SAFETY: a estrutura leva o seu tamanho; o instantâneo fecha-se.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(Unsure);
        }
        let snapshot = Handle(snapshot);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot.0, &mut entry) == 0 {
            return Err(Unsure);
        }
        loop {
            let (pid, mut its) = (entry.th32ProcessID, 0);
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case(name) {
                if ProcessIdToSessionId(pid, &mut its) == 0 {
                    unsure = true;
                } else if its == session {
                    match check(pid) {
                        Ok(true) => return Ok(Some(pid)),
                        Ok(false) => {}
                        Err(Unsure) => unsure = true,
                    }
                }
            }
            if Process32NextW(snapshot.0, &mut entry) == 0 {
                unsure |= GetLastError() != ERROR_NO_MORE_FILES;
                break;
            }
        }
    }
    if unsure { Err(Unsure) } else { Ok(None) }
}

/// `Ok(false)`: viu-se que é outra coisa.
unsafe fn genuine(pid: u32, wanted: &str) -> Result<bool, Unsure> {
    // SAFETY: tampões com o tamanho declarado; o que se abre fecha-se.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(Unsure);
        }
        let process = Handle(process);
        let (mut path, mut length) = ([0u16; 520], 520);
        if QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) == 0 {
            return Err(Unsure);
        }
        if from_wide(&path).to_lowercase() != wanted {
            return Ok(false);
        }
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(process.0, TOKEN_QUERY, &mut token) == 0 {
            return Err(Unsure);
        }
        let token = Handle(token);
        let (mut user, mut size) = ([0u64; 64], 0);
        if GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size) == 0 {
            return Err(Unsure);
        }
        Ok(IsWellKnownSid((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, WinLocalSystemSid) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só lê. Com a sessão aberta e sem menu, não há nenhum; e o que se procura encontra-se.
    #[test]
    fn finds_a_process_of_this_session_by_name() {
        let mut session = 0;
        // SAFETY: este processo.
        unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
        let own = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        let started = std::time::Instant::now();
        assert!(matches!(find(session, &own, |_| Ok(true)), Ok(Some(_))));
        assert!(matches!(find(u32::MAX, &own, |_| Ok(true)), Ok(None)));
        println!("processos vistos duas vezes em {:?}; ecrã do Windows: {}", started.elapsed(), logon(session));
    }
}
