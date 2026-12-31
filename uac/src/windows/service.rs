//! O serviço `BindnetUac` (LocalSystem): espera por um UAC e lança o ajudante, um por pedido.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING,
    SERVICE_STATUS, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};
use windows_sys::Win32::System::Threading::TerminateProcess;

use super::system::{Handle, failed, wide};
use super::{Result, log, observe, registry, spawn};

pub const NAME: &str = "BindnetUac";
static STOP: AtomicBool = AtomicBool::new(false);

pub fn run() -> Result {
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
    if control == SERVICE_CONTROL_STOP || control == SERVICE_CONTROL_SHUTDOWN {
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
        now.dwControlsAccepted = SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN;
        SetServiceStatus(status, &now);
        watch();
        now.dwCurrentState = SERVICE_STOPPED;
        SetServiceStatus(status, &now);
    }
}

fn watch() {
    let mut child: Option<(u32, Handle)> = None;
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: sem argumentos.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        let prompt = observe::consent(session).filter(|_| observe::unlocked(session) && !registry::controllers().is_empty());
        if prompt == child.as_ref().map(|(consent, _)| *consent) {
            continue;
        }
        stop(child.take());
        if let Some(consent) = prompt {
            match spawn::helper(session, consent) {
                Ok(process) => child = Some((consent, process)),
                Err(problem) => log::line(&problem),
            }
        }
    }
    stop(child);
}

/// O ajudante sai sozinho; isto é a segurança se não sair.
fn stop(child: Option<(u32, Handle)>) {
    if let Some((_, process)) = child {
        std::thread::sleep(Duration::from_millis(400));
        // SAFETY: o identificador é do ajudante que lançámos.
        unsafe { TerminateProcess(process.0, 0) };
    }
}
