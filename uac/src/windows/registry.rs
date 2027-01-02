//! As chaves públicas autorizadas, em HKLM, onde só um administrador escreve.
pub mod grant;
mod turn;
pub mod unlock;
pub mod view;

pub use view::{identity, may_view, viewers};

use bindnet_uac::{MAX_CONTROLLERS, PublicKey};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_BINARY, RRF_RT_REG_BINARY, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};

use super::Result;
use super::system::wide;

const KEY: &str = r"SOFTWARE\Bindnet\Uac";
const PROMPTS: &str = "Controllers";
const WINDOWS: &str = "Windows";
const LOCK: &str = "Lock";

/// Quem responde aos UAC.
pub fn controllers() -> Vec<PublicKey> {
    read(PROMPTS)
}

/// Quem mexe também nas janelas de administrador.
pub fn windows() -> Vec<PublicKey> {
    read(WINDOWS)
}

/// Quem escreve no ecrã bloqueado.
pub fn locks() -> Vec<PublicKey> {
    read(LOCK)
}

fn read(value: &str) -> Vec<PublicKey> {
    let mut data = [0u8; 32 * MAX_CONTROLLERS];
    let mut size = data.len() as u32;
    let (key, value) = (wide(KEY), wide(value));
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    if read != 0 {
        return Vec::new();
    }
    data[..size as usize].chunks_exact(32).filter_map(|key| key.try_into().ok()).collect()
}

pub fn keep(controllers: &[PublicKey], windows: &[PublicKey], locks: &[PublicKey]) -> Result {
    // Primeiro o que dá mais: uma falha a meio não deixa o bloqueio a quem se acabou de retirar.
    write(LOCK, locks)?;
    write(PROMPTS, controllers)?;
    write(WINDOWS, windows)
}

fn write(value: &str, keys: &[PublicKey]) -> Result {
    set(value, &keys.concat())
}

fn set(value: &str, data: &[u8]) -> Result {
    let (key, value) = (wide(KEY), wide(value));
    // SAFETY: o tamanho declarado é o dos dados.
    let wrote = unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), REG_BINARY, data.as_ptr().cast(), data.len() as u32) };
    if wrote == 0 { Ok(()) } else { Err(format!("gravar no registo: erro {wrote} do Windows")) }
}

/// Retirar tudo não espera por ninguém: sem o trinco, retira na mesma.
pub fn forget() {
    let _turn = turn::take();
    let key = wide(KEY);
    // SAFETY: textos terminados em zero.
    unsafe {
        for value in [unlock::UNLOCKERS, unlock::STOPPED, PROMPTS, WINDOWS, LOCK, view::VIEWERS, view::FAR] {
            RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), wide(value).as_ptr());
        }
        RegDeleteTreeW(HKEY_LOCAL_MACHINE, key.as_ptr());
    }
}
