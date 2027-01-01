//! Abrir um canal do `bindnet-uac`, e só o verdadeiro. Qualquer programa da pessoa pode criar um com o
//! mesmo nome antes do ajudante e ficar à espera do PIN; o que não pode é pô-lo em nome do SYSTEM.
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows_sys::Win32::Security::{IsWellKnownSid, OWNER_SECURITY_INFORMATION, WinLocalSystemSid};

/// `None`: não há canal, ou quem o criou não é o SYSTEM.
pub fn open(name: &str) -> Option<NamedPipeClient> {
    static SAID: AtomicBool = AtomicBool::new(false);
    let pipe = ClientOptions::new().open(name).ok()?;
    if owned_by_system(&pipe) {
        return Some(pipe);
    }
    if !SAID.swap(true, Ordering::SeqCst) {
        eprintln!("canal do bindnet-uac recusado: não foi criado pelo SYSTEM");
    }
    None
}

/// Qualquer erro conta como não.
fn owned_by_system(pipe: &NamedPipeClient) -> bool {
    let (mut owner, mut descriptor) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: o identificador é do canal aberto; o descritor devolvido liberta-se, e o dono aponta para ele.
    unsafe {
        let failed = GetSecurityInfo(
            pipe.as_raw_handle().cast(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        );
        let system = failed == 0 && !owner.is_null() && IsWellKnownSid(owner, WinLocalSystemSid) != 0;
        if !descriptor.is_null() {
            LocalFree(descriptor.cast());
        }
        system
    }
}
