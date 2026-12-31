//! O que o Windows diz do momento: há UAC? A sessão está desbloqueada? Na dúvida, não.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bindnet_uac::Desktop;
use windows_sys::Win32::Security::{GetTokenInformation, IsWellKnownSid, TOKEN_QUERY, TOKEN_USER, TokenUser, WinLocalSystemSid};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME};
use windows_sys::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};

mod window;

pub use window::{administrator, dragging, true_pixels};

use super::system::{Handle, from_wide, system_folder};

/// O `consent.exe` verdadeiro (de System32, a correr como SYSTEM) desta sessão.
pub fn consent(session: u32) -> Option<u32> {
    let wanted = system_folder().join("consent.exe").to_string_lossy().to_lowercase();
    // SAFETY: a estrutura leva o seu tamanho; o instantâneo fecha-se.
    unsafe {
        let snapshot = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot.0, &mut entry);
        while more != 0 {
            let (pid, mut its) = (entry.th32ProcessID, 0);
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case("consent.exe")
                && ProcessIdToSessionId(pid, &mut its) != 0
                && its == session
                && genuine(pid, &wanted)
            {
                return Some(pid);
            }
            more = Process32NextW(snapshot.0, &mut entry);
        }
    }
    None
}

unsafe fn genuine(pid: u32, wanted: &str) -> bool {
    // SAFETY: tampões com o tamanho declarado; o que se abre fecha-se.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let process = Handle(process);
        let (mut path, mut length) = ([0u16; 520], 520);
        if QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) == 0 || from_wide(&path).to_lowercase() != wanted {
            return false;
        }
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(process.0, TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = Handle(token);
        let (mut user, mut size) = ([0u64; 64], 0);
        GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size) != 0
            && IsWellKnownSid((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, WinLocalSystemSid) != 0
    }
}

pub fn unlocked(session: u32) -> bool {
    let (mut data, mut size) = (std::ptr::null_mut(), 0);
    // SAFETY: o Windows devolve a memória, que se liberta depois de lida.
    unsafe {
        if WTSQuerySessionInformationW(std::ptr::null_mut(), session, WTSSessionInfoEx, &mut data, &mut size) == 0 {
            return false;
        }
        let about = data.cast::<WTSINFOEXW>();
        // 1 é WTS_SESSIONSTATE_UNLOCK.
        let open = size as usize >= size_of::<WTSINFOEXW>() && (*about).Level == 1 && (*about).Data.WTSInfoExLevel1.SessionFlags == 1;
        WTSFreeMemory(data.cast());
        open
    }
}

/// O mesmo, visto há menos de 50 ms: perguntá-lo a cada movimento do rato atrasava-o. O bloqueio muda
/// também a secretária, e essa confere-se sempre.
fn lately_unlocked(session: u32) -> bool {
    static SEEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *seen {
        Some((at, open)) if at.elapsed() < Duration::from_millis(50) => open,
        _ => {
            let open = unlocked(session);
            *seen = Some((Instant::now(), open));
            open
        }
    }
}

/// O nome da secretária que recebe os gestos.
fn receiving() -> String {
    let mut name = [0u16; 64];
    let mut needed = 0;
    // SAFETY: o tamanho declarado é o do tampão; a secretária fecha-se.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, 1);
        if desktop.is_null() {
            return String::new();
        }
        let read = GetUserObjectInformationW(desktop, UOI_NAME, name.as_mut_ptr().cast(), size_of_val(&name) as u32, &mut needed);
        CloseDesktop(desktop);
        if read != 0 { from_wide(&name) } else { String::new() }
    }
}

/// `prompt`: o `consent.exe` a que se responde, se for o caso.
pub fn desktop(session: u32, prompt: Option<u32>) -> Desktop {
    let name = receiving();
    Desktop {
        secure: name.eq_ignore_ascii_case("Winlogon"),
        ordinary: name.eq_ignore_ascii_case("Default"),
        consent: prompt.is_some() && consent(session) == prompt,
        unlocked: if prompt.is_some() { unlocked(session) } else { lately_unlocked(session) },
    }
}
