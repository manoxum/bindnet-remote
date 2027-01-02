//! O serviço temporário: lança o ensaio na secretária do UAC da sessão da consola e espera.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_PROCESS_ABORTED, WAIT_OBJECT_0};
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};
use windows_sys::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};

use super::system::{failed, wide};
use super::{Result, report, spawn};

pub const NAME: &str = "BindnetUacProbe";
/// Acima disto o ensaio é morto.
pub const LONGEST: Duration = Duration::from_secs(330);
/// Qual dos ensaios se lança.
static WHAT: OnceLock<&str> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);

pub fn run(what: &'static str) -> Result {
    let _ = WHAT.set(what);
    let mut name = wide(NAME);
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(main) },
        SERVICE_TABLE_ENTRYW { lpServiceName: std::ptr::null_mut(), lpServiceProc: None },
    ];
    // SAFETY: a tabela termina numa entrada vazia e vive até a chamada voltar.
    let started = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
    if started != 0 { Ok(()) } else { Err(failed("arrancar como serviço")) }
}

unsafe extern "system" fn handle(control: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    if control == SERVICE_CONTROL_STOP {
        STOP.store(true, Ordering::SeqCst);
    }
    0
}

unsafe extern "system" fn main(_: u32, _: *mut *mut u16) {
    // SAFETY: o nome vive durante o registo; a estrutura é nossa.
    unsafe {
        let status = RegisterServiceCtrlHandlerExW(wide(NAME).as_ptr(), Some(handle), std::ptr::null());
        if status.is_null() {
            return;
        }
        let mut now: SERVICE_STATUS = std::mem::zeroed();
        now.dwServiceType = SERVICE_WIN32_OWN_PROCESS;
        now.dwCurrentState = SERVICE_RUNNING;
        now.dwControlsAccepted = SERVICE_ACCEPT_STOP;
        SetServiceStatus(status, &now);
        if let Err(problem) = watch() {
            report::line(&format!("falhou: {problem}"));
            // Quem espera por este serviço não pode contar com o ensaio terminado.
            now.dwWin32ExitCode = ERROR_PROCESS_ABORTED;
        }
        now.dwCurrentState = SERVICE_STOPPED;
        SetServiceStatus(status, &now);
    }
}

fn watch() -> Result {
    // SAFETY: sem argumentos.
    let session = unsafe { WTSGetActiveConsoleSessionId() };
    let child = spawn::helper(session, WHAT.get().copied().unwrap_or("capture"), spawn::SECURE)?;
    let started = Instant::now();
    // SAFETY: o identificador é do processo que lançámos.
    while unsafe { WaitForSingleObject(child.0, 200) } != WAIT_OBJECT_0 {
        if STOP.load(Ordering::SeqCst) || started.elapsed() > LONGEST {
            report::line(if STOP.load(Ordering::SeqCst) { "parado a pedido" } else { "o ensaio não saiu a tempo: terminado" });
            // Terminar não é imediato, e o guião só avança com isto parado.
            // SAFETY: o identificador é do processo que lançámos.
            let ended = unsafe {
                TerminateProcess(child.0, 1);
                WaitForSingleObject(child.0, 5000) == WAIT_OBJECT_0
            };
            if !ended {
                return Err("o ensaio não terminou".into());
            }
            break;
        }
    }
    Ok(())
}
