//! Quem pode ver e responder dentro da projeção. Só se escreve à frente do computador; sem nada escrito, está desligado.
use bindnet_uac::{Identity, PublicKey};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};

use crate::windows::system::wide;

pub const VIEWERS: &str = "View";
/// Legível só por SYSTEM e administradores: é onde está a chave privada.
const SECRET: &str = r"SOFTWARE\Bindnet\Uac\View";

pub fn viewers() -> Vec<PublicKey> {
    super::read(VIEWERS)
}

/// Ainda agora pode.
pub fn may_view(key: &PublicKey) -> bool {
    viewers().contains(key)
}

/// A identidade deste ajudante; `None` se nunca se ligou.
pub fn identity() -> Option<Identity> {
    let (mut data, mut size) = ([0u8; 256], 256);
    let (key, value) = (wide(SECRET), wide("Identity"));
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    let identity = (read == 0).then(|| Identity::load(&data[..size as usize])).flatten();
    data.fill(0);
    identity
}
