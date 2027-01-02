//! O serviço `BindnetUac` (LocalSystem): lança o ajudante de cada UAC e, se alguém
//! foi autorizado a isso, o das janelas de administrador e o do ecrã bloqueado.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING,
    SERVICE_STATUS, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, TerminateProcess, WaitForSingleObject};

use super::system::{Handle, event, failed, wide};
use super::{Result, log, observe, pipe, registry, spawn};

mod retire;
mod standing;
mod unlock;

use standing::Standing;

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
        let stop = event();
        std::thread::scope(|scope| {
            if let Some(stop) = &stop {
                // Um identificador do sistema serve em qualquer fio, e este acaba antes de ele se fechar.
                let end = stop.0 as usize;
                scope.spawn(move || retire::run(end as HANDLE));
            }
            watch();
            stop.iter().for_each(Handle::signal);
        });
        now.dwCurrentState = SERVICE_STOPPED;
        SetServiceStatus(status, &now);
    }
}

fn watch() {
    let mut prompt: Option<(u32, Handle)> = None;
    // O último pedido que teve ajudante: lançar outro para o mesmo não esquece que alguém lá mexeu.
    let mut had = None;
    let mut window = Standing::new("windows", spawn::ORDINARY);
    let mut lock = Standing::new("lock", spawn::SECURE);
    let mut unlock = unlock::Unlocking::new();
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: sem argumentos.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        let consent =
            observe::consent(session).filter(|_| observe::unlocked(session) && !(registry::controllers().is_empty() && registry::viewers().is_empty()));
        if consent != prompt.as_ref().map(|(consent, _)| *consent) {
            stop(prompt.take());
            prompt = consent.and_then(|consent| launch(session, consent, had == Some(consent)).map(|process| (consent, process)));
            had = prompt.as_ref().map(|(consent, _)| *consent).or(had);
        }
        window.tend(session, !registry::windows().is_empty(), || observe::unlocked(session));
        // Só com chaves autorizadas e o Windows a dizer que está bloqueada.
        // Sem ninguém com sessão aberta (ecrã de entrada) não há agente: não se lança.
        lock.tend(session, !registry::locks().is_empty() && observe::locked(session), || pipe::signed_in(session));
        unlock.tend(session);
    }
    stop(prompt);
    window.stop();
    lock.stop();
    unlock.stop();
}

fn launch(session: u32, consent: u32, again: bool) -> Option<Handle> {
    spawn::helper(session, &format!("helper {consent}{}", if again { " again" } else { "" }), spawn::SECURE).inspect_err(|problem| log::line(problem)).ok()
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
