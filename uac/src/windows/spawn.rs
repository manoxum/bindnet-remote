//! O serviço (sessão 0) lança o ajudante como SYSTEM na sessão da consola: em `winsta0\Winlogon` para
//! um UAC, em `winsta0\Default` para as janelas de administrador.
use windows_sys::Win32::Security::{DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TOKEN_ALL_ACCESS, TokenPrimary, TokenSessionId};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CreateProcessAsUserW, GetCurrentProcess, OpenProcessToken, PROCESS_INFORMATION, STARTUPINFOW};

use super::Result;
use super::system::{Handle, failed, wide};

pub fn helper(session: u32, consent: Option<u32>) -> Result<Handle> {
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    let exe = exe.to_str().ok_or("caminho do programa")?;
    let (what, desktop) = consent.map_or(("windows".into(), r"winsta0\Default"), |consent| (format!("helper {consent}"), r"winsta0\Winlogon"));
    let (mut line, mut desktop) = (wide(&format!("\"{exe}\" {what}")), wide(desktop));
    // SAFETY: estruturas nossas e com o seu tamanho; o que se abre fecha-se.
    unsafe {
        let mut own = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own) == 0 {
            return Err(failed("abrir o meu testemunho"));
        }
        let own = Handle(own);
        let mut token = std::ptr::null_mut();
        if DuplicateTokenEx(own.0, TOKEN_ALL_ACCESS, std::ptr::null(), SecurityImpersonation, TokenPrimary, &mut token) == 0 {
            return Err(failed("copiar o testemunho"));
        }
        let token = Handle(token);
        if SetTokenInformation(token.0, TokenSessionId, (&raw const session).cast(), size_of::<u32>() as u32) == 0 {
            return Err(failed("mudar de sessão"));
        }
        let mut startup: STARTUPINFOW = std::mem::zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        startup.lpDesktop = desktop.as_mut_ptr();
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        let started = CreateProcessAsUserW(
            token.0,
            wide(exe).as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        );
        if started == 0 {
            return Err(failed("lançar o ajudante"));
        }
        drop(Handle(process.hThread));
        Ok(Handle(process.hProcess))
    }
}
