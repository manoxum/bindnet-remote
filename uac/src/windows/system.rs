//! Pedaços comuns do Windows.
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, PSID, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcessId};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
};

pub const ERROR: u32 = MB_ICONERROR;
pub const INFORMATION: u32 = MB_ICONINFORMATION;
/// Sim ou não, com o «Não» escolhido.
pub const QUESTION: u32 = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2;
pub const YES: i32 = 6;

/// Um identificador que se fecha sozinho.
pub struct Handle(pub HANDLE);

impl Handle {
    /// Dá sinal a um acontecimento.
    pub fn signal(&self) {
        // SAFETY: o identificador está aberto.
        unsafe { windows_sys::Win32::System::Threading::SetEvent(self.0) };
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: só se guardam identificadores que abrimos.
        unsafe { CloseHandle(self.0) };
    }
}

/// Um SID em texto.
///
/// # Safety
/// `sid` aponta para um SID válido.
pub unsafe fn sid(sid: PSID) -> Option<String> {
    let mut text = std::ptr::null_mut();
    // SAFETY: o texto devolvido lê-se até ao zero e liberta-se com LocalFree.
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return None;
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Some(sid)
    }
}

/// De quem é um testemunho.
pub fn user(token: &Handle) -> Option<String> {
    let (mut user, mut size) = ([0u64; 64], 0);
    // SAFETY: tampão alinhado e com o tamanho declarado; o SID aponta para ele.
    unsafe {
        let read = GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size);
        (read != 0).then(|| sid((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid)).flatten()
    }
}

/// Um acontecimento sem nome, que fica à mão até se repor.
pub fn event() -> Option<Handle> {
    // SAFETY: sem argumentos.
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    (!event.is_null()).then_some(Handle(event))
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|unit| *unit == 0).unwrap_or(text.len())])
}

pub fn failed(what: &str) -> String {
    // SAFETY: sem argumentos.
    format!("{what}: erro {} do Windows", unsafe { GetLastError() })
}

pub fn message(text: &str, flags: u32) -> i32 {
    // SAFETY: os dois textos terminam em zero e vivem durante a chamada.
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Bindnet").as_ptr(), flags | MB_SETFOREGROUND | MB_TOPMOST) }
}

pub fn system_folder() -> PathBuf {
    let mut buffer = [0u16; 260];
    // SAFETY: o tamanho declarado é o do tampão.
    unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    from_wide(&buffer).into()
}

/// Pela API e não pelo ambiente, que a pessoa pode mudar.
pub fn program_files() -> Option<PathBuf> {
    let mut path = std::ptr::null_mut();
    // SAFETY: o texto devolvido lê-se até ao zero e liberta-se com CoTaskMemFree.
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut path) != 0 {
            return None;
        }
        let length = (0..).take_while(|at| *path.add(*at) != 0).count();
        let folder = String::from_utf16_lossy(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        Some(folder.into())
    }
}

/// A sessão do Windows em que este processo corre.
pub fn own_session() -> Option<u32> {
    let mut session = 0;
    // SAFETY: `session` é nossa.
    (unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) } != 0).then_some(session)
}
