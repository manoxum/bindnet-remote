//! O canal com o agente da pessoa: só ela e o SYSTEM, só deste computador, uma só instância.
mod line;
#[cfg(test)]
pub mod tests;

pub use line::{Heard, Line};

use bindnet_uac::Mode;
use windows_sys::Win32::Foundation::{ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE};
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;

use super::Result;
use super::helper::LARGEST;
use super::system::{Handle, failed, user, wide};

/// O SID, em texto, de quem tem a sessão aberta.
fn owner(session: u32) -> Result<String> {
    let mut token = std::ptr::null_mut();
    // SAFETY: o testemunho devolvido fecha-se.
    if unsafe { WTSQueryUserToken(session, &mut token) } == 0 {
        return Err(failed("ler quem tem a sessão"));
    }
    user(&Handle(token)).ok_or_else(|| failed("ler o SID"))
}

/// Há uma pessoa com sessão aberta: sem ela não há agente nem com quem falar. Só o SYSTEM o sabe.
pub fn signed_in(session: u32) -> bool {
    owner(session).is_ok()
}

/// O canal onde se oferece a visão de um UAC.
pub fn view_line(session: u32) -> Result<Line> {
    Line::new(open(bindnet_uac::VIEW_PIPE, &rules(session)?, Line::FLAGS, 64 * 1024)?, LARGEST)
}

/// O canal por onde chega o PIN cifrado.
pub fn unlock_line(session: u32) -> Result<Line> {
    Line::new(open(bindnet_uac::UNLOCK_PIPE, &rules(session)?, Line::FLAGS, 512)?, bindnet_uac::lock::ASK_SIZE)
}

/// O canal do processo elevado que liga quem vê. Qualquer programa da mesma sessão lhe pode falar (as outras recusam-se
/// ao entrar): nada do que lá chega vale sem o código. O dono são os administradores, e o agente confere-o.
pub fn enrol_line(largest: usize) -> Result<Line> {
    let rules = "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)S:(ML;;NW;;;ME)";
    Line::new(open(bindnet_uac::ENROL_PIPE, rules, Line::FLAGS, 512)?, largest)
}

/// O canal do serviço por onde só se retira. Quem entra de outra sessão recusa-se ao entrar.
pub fn retire_line() -> Result<Line> {
    let rules = "O:SYD:P(A;;GA;;;SY)(A;;GRGW;;;IU)S:(ML;;NW;;;ME)";
    Line::new(open(bindnet_uac::RETIRE_PIPE, rules, Line::FLAGS, 512)?, bindnet_uac::RETIRE_SIZE)
}

/// O dono diz-se: sem isto era o grupo dos administradores, e o agente não distinguia este canal de um
/// criado por outro programa.
fn rules(session: u32) -> Result<String> {
    Ok(format!("O:SYD:P(A;;GA;;;SY)(A;;GRGW;;;{})", owner(session)?))
}

fn open(name: &str, rules: &str, flags: u32, size: u32) -> Result<Handle> {
    let rules = wide(rules);
    // SAFETY: o descritor vive até o canal estar criado; depois liberta-se.
    unsafe {
        let mut descriptor = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) == 0 {
            return Err(failed("permissões do canal"));
        }
        let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
        let pipe = CreateNamedPipeW(
            wide(name).as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | flags,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            size,
            size.min(4096),
            0,
            &attributes,
        );
        let problem = (pipe == INVALID_HANDLE_VALUE).then(|| failed("criar o canal"));
        LocalFree(descriptor.cast());
        // Só se guarda um canal que existe: guardar o inválido mandava fechá-lo.
        problem.map_or_else(|| Ok(Handle(pipe)), Err)
    }
}

pub struct Pipe(Handle);

impl Pipe {
    pub fn create(session: u32, mode: Mode) -> Result<Self> {
        let name = match mode {
            Mode::Prompt => bindnet_uac::PIPE,
            Mode::Window => bindnet_uac::WINDOW_PIPE,
            Mode::Lock => bindnet_uac::LOCK_PIPE,
        };
        open(name, &rules(session)?, 0, 512).map(Self)
    }

    pub fn wait(&self) -> Result {
        // SAFETY: o canal é nosso; sem operação assíncrona.
        let connected = unsafe { ConnectNamedPipe((self.0).0, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
        if connected { Ok(()) } else { Err(failed("esperar pelo agente")) }
    }

    pub fn write(&self, message: &[u8]) -> Result {
        let mut written = 0;
        // SAFETY: o tamanho declarado é o da mensagem.
        let done = unsafe { WriteFile((self.0).0, message.as_ptr(), message.len() as u32, &mut written, std::ptr::null_mut()) };
        if done != 0 { Ok(()) } else { Err(failed("escrever no canal")) }
    }

    /// Uma mensagem; `None` quando o agente fecha ou manda mais do que cabe.
    pub fn read<'a>(&self, buffer: &'a mut [u8]) -> Option<&'a [u8]> {
        let mut read = 0;
        // SAFETY: o tamanho declarado é o do tampão.
        let done = unsafe { ReadFile((self.0).0, buffer.as_mut_ptr(), buffer.len() as u32, &mut read, std::ptr::null_mut()) };
        (done != 0).then(|| &buffer[..read as usize])
    }
}
