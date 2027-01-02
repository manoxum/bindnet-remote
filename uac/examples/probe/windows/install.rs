//! `probe run`: o serviço temporário, sempre apagado no fim.
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ControlService, CreateServiceW, DeleteService, OpenSCManagerW, QueryServiceStatus, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_MANAGER_CREATE_SERVICE, SERVICE_ALL_ACCESS, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL, SERVICE_STATUS, SERVICE_STOPPED,
    SERVICE_WIN32_OWN_PROCESS, StartServiceW,
};
use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;

use super::system::{Handle, failed, program_files, wide};
use super::{Result, folder, report, service};

const LIMIT: Duration = Duration::from_secs(345);

/// Ao sair, também em erro: parar, apagar e fechar.
struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: o identificador é do serviço que criámos; parar um já parado não faz nada.
        unsafe {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            ControlService(self.0, SERVICE_CONTROL_STOP, &mut status);
            DeleteService(self.0);
            CloseServiceHandle(self.0);
        }
    }
}

/// Pede que pare e espera que tenha parado.
fn stop(service: &Service) -> Result {
    let asked = Instant::now();
    // SAFETY: a estrutura é nossa.
    let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: o serviço é nosso.
    unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) };
    while asked.elapsed() < Duration::from_secs(10) {
        // SAFETY: o serviço é nosso.
        if unsafe { QueryServiceStatus(service.0, &mut status) } != 0 && status.dwCurrentState == SERVICE_STOPPED {
            return if status.dwWin32ExitCode == 0 { Ok(()) } else { Err("o serviço não terminou o ensaio".into()) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("o serviço não parou".into())
}

/// Com uma nova tentativa: o da execução anterior pode demorar um instante a desaparecer.
fn create(command: &str) -> Result<Service> {
    let asked = Instant::now();
    loop {
        match attempt(command) {
            Err(problem) if asked.elapsed() < Duration::from_secs(5) && problem.contains("erro 1072 ") => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
}

/// Só cria: se o nome já existir, recusa e não toca no que lá está.
fn attempt(command: &str) -> Result<Service> {
    // SAFETY: textos terminados em zero; o gestor fecha-se.
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE);
        if manager.is_null() {
            return Err(failed("abrir o gestor de serviços"));
        }
        let (name, command) = (wide(service::NAME), wide(command));
        let (none, no_tag) = (std::ptr::null(), std::ptr::null_mut());
        let made = CreateServiceW(
            manager,
            name.as_ptr(),
            name.as_ptr(),
            SERVICE_ALL_ACCESS,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_DEMAND_START,
            SERVICE_ERROR_NORMAL,
            command.as_ptr(),
            none,
            no_tag,
            none,
            none,
            none,
        );
        let made = if made.is_null() { Err(failed("criar o serviço BindnetUacProbe (já existe?)")) } else { Ok(Service(made)) };
        CloseServiceHandle(manager);
        made
    }
}

/// O guião tem-no enquanto a pessoa está nos passos dele; larga-o para parar, e o Windows larga-o se ele morrer.
fn guide(name: &str) -> Result<Handle> {
    if !name.starts_with("BindnetUacProbe-") || !name.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'-') {
        return Err("nome do guião".into());
    }
    // SAFETY: o texto termina em zero; o que se abre fecha-se.
    let mutex = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(&format!("Local\\{name}")).as_ptr()) };
    if mutex.is_null() { Err(failed("abrir o sinal do guião")) } else { Ok(Handle(mutex)) }
}

pub fn run(what: &str, guided: Option<&str>) -> Result {
    // SAFETY: sem argumentos.
    if unsafe { IsUserAnAdmin() } == 0 {
        return Err("abra a consola como administrador".into());
    }
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    // Vai correr como SYSTEM: só de onde um utilizador não o possa trocar.
    if !program_files().is_some_and(|all| exe.starts_with(all)) {
        return Err("copie o probe.exe para uma pasta dentro de Program Files e corra-o de lá".into());
    }
    let guide = guided.map(guide).transpose()?;
    let started = Instant::now();
    let service = create(&format!("\"{}\" service {what}", exe.display()))?;
    let folder = folder::create()?;
    // SAFETY: o serviço é nosso; sem argumentos a passar.
    if unsafe { StartServiceW(service.0, 0, std::ptr::null()) } == 0 {
        return Err(failed("arrancar o serviço"));
    }
    // Fica já marcado: desaparece ao parar, mesmo que esta consola se feche.
    // SAFETY: o serviço é nosso.
    unsafe { DeleteService(service.0) };
    println!("À espera de um pedido de administrador. Abra um agora, por exemplo Iniciar > cmd > «Executar como administrador».");
    loop {
        std::thread::sleep(Duration::from_millis(500));
        // SAFETY: a estrutura é nossa.
        let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: o serviço é nosso.
        if unsafe { QueryServiceStatus(service.0, &mut status) } == 0 {
            return Err(failed("ver o estado do serviço"));
        }
        if status.dwCurrentState == SERVICE_STOPPED {
            break;
        }
        // SAFETY: o identificador está aberto.
        if guide.as_ref().is_some_and(|guide| unsafe { WaitForSingleObject(guide.0, 0) } != WAIT_TIMEOUT) {
            break;
        }
        if started.elapsed() > LIMIT {
            eprintln!("passou o tempo todo: a parar");
            break;
        }
    }
    // Só se lê o registo, e só se volta ao guião, com o serviço parado e o que ele lançou terminado.
    let stopped = stop(&service);
    drop(service);
    println!("\n{}", std::fs::read_to_string(folder.join(report::FILE)).unwrap_or_else(|_| "sem registo".into()));
    println!("Resultados em {}", folder.display());
    stopped
}
