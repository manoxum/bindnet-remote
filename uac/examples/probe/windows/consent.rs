//! Os `consent.exe` de uma sessão. O critério do verdadeiro é o de `src/windows/observe/consent.rs`,
//! aqui por processo, porque a janela em foco pode não ser do primeiro.
use windows_sys::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{GetTokenInformation, IsWellKnownSid, TOKEN_QUERY, TOKEN_USER, TokenUser, WinLocalSystemSid};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};

use super::system::{Handle, from_wide, system_folder};

/// Todos os `consent.exe` da sessão, verdadeiros ou não.
pub fn named(session: u32) -> Vec<u32> {
    running(session, "consent.exe")
}

/// Todos os processos com esse nome na sessão.
pub fn running(session: u32, name: &str) -> Vec<u32> {
    all(session).into_iter().filter(|(_, its)| its.eq_ignore_ascii_case(name)).map(|(pid, _)| pid).collect()
}

/// Todos os processos da sessão, com o nome do ficheiro.
pub fn all(session: u32) -> Vec<(u32, String)> {
    let mut found = Vec::new();
    // SAFETY: a estrutura leva o seu tamanho; o instantâneo fecha-se.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let snapshot = Handle(snapshot);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot.0, &mut entry) != 0;
        while more {
            let (pid, mut its) = (entry.th32ProcessID, 0);
            if ProcessIdToSessionId(pid, &mut its) != 0 && its == session {
                found.push((pid, from_wide(&entry.szExeFile)));
            }
            more = Process32NextW(snapshot.0, &mut entry) != 0;
        }
    }
    found
}

fn open(pid: u32) -> Option<Handle> {
    // SAFETY: só números; o que se abre fecha-se.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    (!process.is_null()).then(|| Handle(process))
}

/// De System32, a correr como SYSTEM e desta sessão. Na dúvida, não.
pub fn genuine(pid: u32, session: u32) -> bool {
    let wanted = system_folder().join("consent.exe").to_string_lossy().to_lowercase();
    let Some(process) = open(pid) else { return false };
    // SAFETY: tampões com o tamanho declarado; o que se abre fecha-se.
    unsafe {
        let mut its = 0;
        let (mut path, mut length) = ([0u16; 520], 520);
        if ProcessIdToSessionId(pid, &mut its) == 0 || its != session || QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) == 0 {
            return false;
        }
        let mut token = std::ptr::null_mut();
        if from_wide(&path).to_lowercase() != wanted || OpenProcessToken(process.0, TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = Handle(token);
        let (mut user, mut size) = ([0u64; 64], 0);
        GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size) != 0
            && IsWellKnownSid((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, WinLocalSystemSid) != 0
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// Há quantos milissegundos o processo nasceu.
pub fn age(pid: u32) -> Option<u64> {
    let process = open(pid)?;
    let none = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut born, mut ended, mut kernel, mut user, mut now) = (none, none, none, none, none);
    // SAFETY: estruturas nossas.
    unsafe {
        if GetProcessTimes(process.0, &mut born, &mut ended, &mut kernel, &mut user) == 0 {
            return None;
        }
        GetSystemTimeAsFileTime(&mut now);
    }
    Some(ticks(now).saturating_sub(ticks(born)) / 10_000)
}
