//! Em `%ProgramData%`, com o nome da pasta de onde o programa corre (`BindnetUacProbe…`), criada de novo e só para SYSTEM e administradores.
use std::path::PathBuf;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath};

use super::Result;
use super::system::{failed, wide};

/// Dono e acesso: administradores e SYSTEM, sem herdar de `ProgramData`.
const ACCESS: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

/// Pela API e não pelo ambiente, que a pessoa pode mudar.
pub fn path() -> Result<PathBuf> {
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    let own = exe.parent().and_then(|folder| folder.file_name()).filter(|name| name.to_string_lossy().starts_with("BindnetUacProbe"));
    let own = own.ok_or("o programa tem de estar numa pasta BindnetUacProbe…")?;
    let mut text = std::ptr::null_mut();
    // SAFETY: o texto devolvido lê-se até ao zero e liberta-se com CoTaskMemFree.
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, std::ptr::null_mut(), &mut text) != 0 {
            return Err("não se sabe onde é o ProgramData".into());
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let folder = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(text, length)));
        CoTaskMemFree(text.cast());
        Ok(folder.join(own))
    }
}

/// Falha se já houver ali alguma coisa, seja pasta, ficheiro ou ligação.
pub fn create() -> Result<PathBuf> {
    let folder = path()?;
    let name = wide(folder.to_str().ok_or("caminho do ProgramData")?);
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: o texto termina em zero; o descritor liberta-se com LocalFree.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(ACCESS).as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) == 0 {
            return Err(failed("preparar as permissões"));
        }
        let security = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
        let made = CreateDirectoryW(name.as_ptr(), &security);
        let problem = (made == 0).then(|| failed(&format!("criar {} (apague-a se já existir)", folder.display())));
        LocalFree(descriptor);
        problem.map_or(Ok(folder), Err)
    }
}
