//! O ícone do tipo do que se arrasta, o mesmo que o Explorador mostraria: pede-se ao sistema só
//! pela extensão, sem o ficheiro, por isso nada do conteúdo sai do outro lado antes de se largar.
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

use super::super::kind_of;

/// Quem o recebe destrói-o. `None`: a referência fica só com o texto.
pub fn of(label: &str) -> Option<HICON> {
    let (end, folder) = kind_of(label);
    let name: Vec<u16> = format!("x.{end}").encode_utf16().chain(Some(0)).collect();
    let attributes = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let flags = SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES;
    // SAFETY: o nome acaba em zero e o que se escreve é nosso, com o tamanho dito; o COM liga-se
    // e desliga-se neste fio.
    unsafe {
        let mut found: SHFILEINFOW = std::mem::zeroed();
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let done = SHGetFileInfoW(name.as_ptr(), attributes, &mut found, size_of::<SHFILEINFOW>() as u32, flags);
        if com >= 0 {
            CoUninitialize();
        }
        (done != 0 && !found.hIcon.is_null()).then_some(found.hIcon)
    }
}
