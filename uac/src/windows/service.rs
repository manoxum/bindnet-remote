//! O serviço `BindnetUac` (LocalSystem): lança o ajudante de cada UAC e, se alguém
//! foi autorizado a isso, o das janelas de administrador.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING,
    SERVICE_STATUS, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, TerminateProcess, WaitForSingleObject};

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
    let mut prompt: Option<(u32, Handle)> = None;
    // O das janelas de administrador fica sempre pronto; sai no fim de cada sessão e lança-se outro.
    let mut window: Option<(u32, Handle)> = None;
    let mut pause = Instant::now();
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: sem argumentos.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        let consent = observe::consent(session).filter(|_| observe::unlocked(session) && !registry::controllers().is_empty());
        if consent != prompt.as_ref().map(|(consent, _)| *consent) {
            stop(prompt.take());
            prompt = consent.and_then(|consent| launch(session, Some(consent)).map(|process| (consent, process)));
        }
        let wanted = !registry::windows().is_empty();
        let ending = window.as_ref().and_then(|(_, process)| ended(process));
        if ending.is_some() || window.as_ref().is_some_and(|(its, _)| *its != session || !wanted) {
            stop(window.take());
        }
        // Acabou mal, por exemplo com o canal ocupado por outro programa: não se insiste sem parar.
        if ending.is_some_and(|code| code != 0) {
            pause = Instant::now() + Duration::from_secs(10);
        }
        if window.is_none() && wanted && Instant::now() >= pause && observe::unlocked(session) {
            window = launch(session, None).map(|process| (session, process));
            if window.is_none() {
                pause = Instant::now() + Duration::from_secs(10);
            }
        }
    }
    stop(prompt);
    stop(window);
}

fn launch(session: u32, consent: Option<u32>) -> Option<Handle> {
    spawn::helper(session, consent).inspect_err(|problem| log::line(problem)).ok()
}

/// O código com que saiu; `None` se ainda corre.
fn ended(process: &Handle) -> Option<u32> {
    let mut code = 0;
    // SAFETY: o identificador é do ajudante que lançámos e `code` é nosso.
    unsafe { (WaitForSingleObject(process.0, 0) == WAIT_OBJECT_0 && GetExitCodeProcess(process.0, &mut code) != 0).then_some(code) }
}

/// O ajudante sai sozinho; isto é a segurança se não sair.
fn stop(child: Option<(u32, Handle)>) {
    if let Some((_, process)) = child {
        // SAFETY: o identificador é do ajudante que lançámos.
        unsafe {
            WaitForSingleObject(process.0, 400);
            TerminateProcess(process.0, 0);
        }
    }
}
