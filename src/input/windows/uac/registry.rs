//! As chaves públicas autorizadas neste computador, lidas de HKLM (quem as escreve é o `bindnet-uac`).
use bindnet_uac::{MAX_CONTROLLERS, PublicKey};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};

pub fn authorized(value: &str) -> Vec<PublicKey> {
    listed(value).unwrap_or_default()
}

/// `None`: não se conseguiu ler, e não se sabe. Sem nada escrito, a lista é vazia.
pub fn listed(value: &str) -> Option<Vec<PublicKey>> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(r"SOFTWARE\Bindnet\Uac"), wide(value));
    let mut data = [0u8; 32 * MAX_CONTROLLERS];
    let mut size = data.len() as u32;
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    match read {
        0 => Some(data[..size as usize].chunks_exact(32).filter_map(|key| key.try_into().ok()).collect()),
        ERROR_FILE_NOT_FOUND => Some(vec![]),
        _ => None,
    }
}
