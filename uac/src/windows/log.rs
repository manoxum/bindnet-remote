//! Registo na pasta do programa (só administradores e SYSTEM escrevem). Nunca teclas, posições
//! nem chaves: só quando, quem (impressão) e quantos.
use std::io::Write;
use std::path::PathBuf;

use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// `...\Bindnet\app\bin\bindnet-uac.exe` regista em `...\Bindnet\uac.log`, que as atualizações
/// não apagam.
fn file() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.ancestors().nth(3)?.join("uac.log"))
}

/// O mesmo, mas uma falha que se repete de 10 em 10 segundos escreve-se uma vez: senão enchia o
/// registo e apagava quem controlou.
pub fn once(text: &str) {
    let last = file().and_then(|path| std::fs::read_to_string(path).ok());
    if !last.is_some_and(|all| all.lines().next_back().is_some_and(|one| one.ends_with(text))) {
        line(text);
    }
}

pub fn line(text: &str) {
    let Some(path) = file() else { return };
    let full = std::fs::metadata(&path).is_ok_and(|about| about.len() > 256 * 1024);
    // O anterior guarda-se: encher o registo não apaga quem controlou.
    if full {
        let _ = std::fs::rename(&path, path.with_extension("log.1"));
    }
    let opened = std::fs::OpenOptions::new().create(true).append(true).open(path);
    let Ok(mut opened) = opened else { return };
    // SAFETY: a estrutura é toda preenchida pela chamada.
    let now = unsafe {
        let mut now = std::mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    let _ = writeln!(opened, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {text}", now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond);
}
