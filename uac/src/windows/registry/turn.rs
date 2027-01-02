//! Um de cada vez a mudar quem pode ver: o serviço retira enquanto a janela elevada pode estar a dar, e quem gravasse por
//! último repunha o que o outro tinha mudado.
use windows_sys::Win32::Foundation::{LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

use crate::windows::Result;
use crate::windows::system::{Handle, failed, wide};

const NAME: &str = r"Global\BindnetUacView";
/// Só SYSTEM e administradores.
const CLOSED: &str = "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)";
/// Quem o tem só lê e grava o registo.
const PATIENCE: u32 = 5_000;

/// Larga-se no fio que o pediu.
pub struct Turn(Handle);

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: o trinco é deste fio.
        unsafe { ReleaseMutex(self.0.0) };
    }
}

/// Sem ele não se muda nada: outro programa pode ter o nome ocupado.
pub fn take() -> Result<Turn> {
    named(NAME, CLOSED, PATIENCE)
}

fn named(name: &str, rules: &str, patience: u32) -> Result<Turn> {
    let (name, rules) = (wide(name), wide(rules));
    // SAFETY: textos terminados em zero; o descritor vive até o trinco estar criado, e liberta-se.
    let mutex = unsafe {
        let mut rule = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), 1, &mut rule, std::ptr::null_mut()) == 0 {
            return Err(failed("permissões do trinco"));
        }
        let about = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rule, bInheritHandle: 0 };
        let mutex = CreateMutexW(&about, 0, name.as_ptr());
        let made = if mutex.is_null() { Err(failed("criar o trinco")) } else { Ok(Handle(mutex)) };
        LocalFree(rule.cast());
        made?
    };
    // SAFETY: o trinco está aberto. Abandonado também é nosso: quem o tinha saiu, e cada gravação é inteira.
    match unsafe { WaitForSingleObject(mutex.0, patience) } {
        WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Turn(mutex)),
        _ => Err("o registo está a ser mudado por outro programa; tente outra vez".into()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Um nome por teste, e de quem corre os testes.
    fn take(name: &str, patience: u32) -> Result<Turn> {
        named(&format!(r"Local\bindnet-uac-ensaio-{}-{name}", std::process::id()), "D:P(A;;GA;;;OW)", patience)
    }

    #[test]
    fn what_one_reads_nobody_changes_before_it_writes() {
        let all = AtomicU32::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..25 {
                        let _turn = take("contar", 5_000).unwrap();
                        let before = all.load(Ordering::SeqCst);
                        std::thread::yield_now();
                        all.store(before + 1, Ordering::SeqCst);
                    }
                });
            }
        });
        assert_eq!(all.into_inner(), 100);
    }

    #[test]
    fn nobody_waits_forever() {
        let held = take("preso", 0).unwrap();
        std::thread::scope(|scope| assert!(scope.spawn(|| take("preso", 20).is_err()).join().unwrap()));
        drop(held);
        std::thread::scope(|scope| assert!(scope.spawn(|| take("preso", 20).is_ok()).join().unwrap()));
    }
}
