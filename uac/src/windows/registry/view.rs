//! Quem pode ver e responder dentro da projeção. Só se escreve à frente do computador; sem nada escrito, está desligado.
use bindnet_uac::{Identity, MAX_CONTROLLERS, PublicKey};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_BINARY, RRF_RT_REG_BINARY, RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetKeySecurity, RegSetValueExW,
};

use crate::windows::Result;
use crate::windows::system::{failed, wide};

pub const VIEWERS: &str = "View";
/// Legível só por SYSTEM e administradores: é onde está a chave privada.
pub(super) const SECRET: &str = r"SOFTWARE\Bindnet\Uac\View";
const CLOSED: &str = "O:BAD:P(A;OICI;KA;;;SY)(A;OICI;KA;;;BA)";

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

/// A mesma, criada se ainda não houver. Uma que não se consiga ler não se troca por outra às escondidas.
pub fn own() -> Result<PublicKey> {
    if let Some(identity) = identity() {
        return Ok(identity.public());
    }
    if stored("Identity")?.is_some() {
        return Err("a identidade deste computador está estragada; retire o acesso e volte a ligar".into());
    }
    let (identity, mut bytes) = Identity::generate().ok_or("sem números ao acaso")?;
    let kept = write(SECRET, "Identity", &bytes);
    bytes.fill(0);
    kept.map(|()| identity.public())
}

/// Junta esta às que já lá estão.
pub fn admit(key: PublicKey) -> Result {
    let _turn = super::turn::take()?;
    let mut viewers = viewers();
    if !viewers.contains(&key) {
        if viewers.len() >= MAX_CONTROLLERS {
            return Err("já há o máximo de computadores autorizados; retire o acesso e volte a ligar os que usa".into());
        }
        viewers.push(key);
    }
    super::write(VIEWERS, &viewers)
}

/// Tira só esta, de ver e de desbloquear: as duas são do mesmo acordo. `false`: já não estava.
pub fn withdraw(key: &PublicKey) -> Result<bool> {
    let _turn = super::turn::take()?;
    let mut taken = false;
    for list in [super::unlock::UNLOCKERS, VIEWERS] {
        let (left, before) = without(super::read(list), key);
        if left.len() != before {
            super::write(list, &left)?;
            taken = true;
        }
    }
    Ok(taken)
}

fn without(mut viewers: Vec<PublicKey>, key: &PublicKey) -> (Vec<PublicKey>, usize) {
    let before = viewers.len();
    viewers.retain(|one| one != key);
    (viewers, before)
}

/// `None` só se nunca se guardou: não conseguir ler é um erro, e não uma conta nova.
pub fn tries() -> Result<Option<Vec<u8>>> {
    stored("Tries")
}

pub fn keep_tries(bytes: &[u8]) -> Result {
    write(SECRET, "Tries", bytes)
}

pub(super) fn stored(value: &str) -> Result<Option<Vec<u8>>> {
    let (mut data, mut size) = ([0u8; 256], 256);
    let (key, value) = (wide(SECRET), wide(value));
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    match read {
        0 => Ok(Some(data[..size as usize].to_vec())),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => Err(format!("ler o registo: erro {read} do Windows")),
    }
}

/// Na subchave fechada, que se cria ou se volta a fechar antes de lá pôr alguma coisa.
pub(super) fn write(path: &str, value: &str, data: &[u8]) -> Result {
    let (path, value, rules) = (wide(path), wide(value), wide(CLOSED));
    // SAFETY: textos terminados em zero; o descritor e a chave libertam-se no fim.
    let wrote = unsafe {
        let (mut rule, mut key) = (std::ptr::null_mut(), std::ptr::null_mut());
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), 1, &mut rule, std::ptr::null_mut()) == 0 {
            return Err(failed("permissões da chave"));
        }
        let about = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rule, bInheritHandle: 0 };
        let (none, access) = (std::ptr::null(), KEY_SET_VALUE | WRITE_DAC);
        let mut done = RegCreateKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, none, 0, access, &about, &mut key, std::ptr::null_mut());
        if done == 0 {
            done = RegSetKeySecurity(key, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, rule);
            if done == 0 {
                done = RegSetValueExW(key, value.as_ptr(), 0, REG_BINARY, data.as_ptr(), data.len() as u32);
            }
            RegCloseKey(key);
        }
        LocalFree(rule.cast());
        done
    };
    if wrote == 0 { Ok(()) } else { Err(format!("gravar no registo: erro {wrote} do Windows")) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_others_stay() {
        assert_eq!(super::without(vec![[1; 32], [2; 32], [3; 32]], &[2; 32]), (vec![[1; 32], [3; 32]], 3));
        assert_eq!(super::without(vec![[1; 32]], &[2; 32]), (vec![[1; 32]], 1));
    }
}
