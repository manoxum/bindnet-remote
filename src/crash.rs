//! Uma falha que mata o agente não deixa rasto no Windows: antes de morrer, escreve no registo o
//! código e onde foi, em deslocamento dentro do executável (ou o endereço, se foi noutro módulo).
use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

pub fn watch() {
    // SAFETY: a função tem a assinatura pedida e vive tanto como o programa.
    unsafe { SetUnhandledExceptionFilter(Some(tell)) };
}

unsafe extern "system" fn tell(failure: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: o sistema entrega um registo válido durante a chamada.
    let (record, base) = unsafe { (&*(*failure).ExceptionRecord, GetModuleHandleW(std::ptr::null()) as usize) };
    let (code, at) = (record.ExceptionCode, record.ExceptionAddress as usize);
    eprintln!("falha: código {code:#x} em {at:#x} (programa em {base:#x}, deslocamento {:#x})", at.wrapping_sub(base));
    // Zero: segue para o tratamento normal, e o programa termina como antes.
    0
}
