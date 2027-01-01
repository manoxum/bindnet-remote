//! O canal com o agente da pessoa: só ela e o SYSTEM, só deste computador, uma só instância.
use bindnet_uac::Mode;
use windows_sys::Win32::Foundation::{ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW};
use windows_sys::Win32::Security::{GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE};
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;

use super::Result;
use super::system::{Handle, failed, wide};

/// O SID, em texto, de quem tem a sessão aberta.
fn user(session: u32) -> Result<String> {
    let mut token = std::ptr::null_mut();
    // SAFETY: tampão alinhado e com o tamanho declarado; o texto do SID liberta-se com LocalFree.
    unsafe {
        if WTSQueryUserToken(session, &mut token) == 0 {
            return Err(failed("ler quem tem a sessão"));
        }
        let token = Handle(token);
        let (mut user, mut size) = ([0u64; 64], 0);
        let mut text = std::ptr::null_mut();
        if GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size) == 0
            || ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text) == 0
        {
            return Err(failed("ler o SID"));
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// Há uma pessoa com sessão aberta: sem ela não há agente nem com quem falar. Só o SYSTEM o sabe.
pub fn signed_in(session: u32) -> bool {
    user(session).is_ok()
}

pub struct Pipe(Handle);

impl Pipe {
    pub fn create(session: u32, mode: Mode) -> Result<Self> {
        let name = match mode {
            Mode::Prompt => bindnet_uac::PIPE,
            Mode::Window => bindnet_uac::WINDOW_PIPE,
            Mode::Lock => bindnet_uac::LOCK_PIPE,
        };
        // O dono diz-se: sem isto era o grupo dos administradores, e o agente não distinguia este canal de um
        // criado por outro programa.
        let rules = wide(&format!("O:SYD:P(A;;GA;;;SY)(A;;GRGW;;;{})", user(session)?));
        // SAFETY: o descritor vive até o canal estar criado; depois liberta-se.
        unsafe {
            let mut descriptor = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) == 0 {
                return Err(failed("permissões do canal"));
            }
            let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
            let pipe = CreateNamedPipeW(
                wide(name).as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                512,
                512,
                0,
                &attributes,
            );
            let problem = (pipe == INVALID_HANDLE_VALUE).then(|| failed("criar o canal"));
            LocalFree(descriptor.cast());
            match problem {
                Some(problem) => Err(problem),
                None => Ok(Self(Handle(pipe))),
            }
        }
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
