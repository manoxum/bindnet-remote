//! As chaves públicas autorizadas, em HKLM, onde só um administrador escreve.
use bindnet_uac::{MAX_CONTROLLERS, PublicKey};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_BINARY, RRF_RT_REG_BINARY, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};

use super::Result;
use super::system::wide;

const KEY: &str = r"SOFTWARE\Bindnet\Uac";
const VALUE: &str = "Controllers";

pub fn controllers() -> Vec<PublicKey> {
    let mut data = [0u8; 32 * MAX_CONTROLLERS];
    let mut size = data.len() as u32;
    let (key, value) = (wide(KEY), wide(VALUE));
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    if read != 0 {
        return Vec::new();
    }
    data[..size as usize].chunks_exact(32).filter_map(|key| key.try_into().ok()).collect()
}

pub fn keep(controllers: &[PublicKey]) -> Result {
    let data = controllers.concat();
    let (key, value) = (wide(KEY), wide(VALUE));
    // SAFETY: o tamanho declarado é o dos dados.
    let wrote = unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), REG_BINARY, data.as_ptr().cast(), data.len() as u32) };
    if wrote == 0 { Ok(()) } else { Err(format!("gravar no registo: erro {wrote} do Windows")) }
}

pub fn forget() {
    let (key, value) = (wide(KEY), wide(VALUE));
    // SAFETY: textos terminados em zero.
    unsafe {
        RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr());
        RegDeleteTreeW(HKEY_LOCAL_MACHINE, key.as_ptr());
    }
}
