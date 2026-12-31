//! Ligar e desligar, à frente do computador e com UAC. Desligado por omissão: sem chave em HKLM
//! e sem serviço, nada disto corre.
use std::path::Path;
use std::process::Command;

use bindnet_uac::{MAX_CONTROLLERS, PublicKey, fingerprint, parse_key};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::system::{ERROR, INFORMATION, QUESTION, YES, failed, message, program_files, system_folder, wide};
use super::{Result, log, registry, service};

/// Sem direitos, pede-os e acaba. `arguments` só leva palavras fixas e hexadecimais.
fn elevated(arguments: &str) -> Result<bool> {
    // SAFETY: sem argumentos.
    if unsafe { IsUserAnAdmin() } != 0 {
        return Ok(true);
    }
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    let (verb, file, arguments) = (wide("runas"), wide(&exe.to_string_lossy()), wide(arguments));
    // SAFETY: textos terminados em zero.
    let started = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), arguments.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    if started as usize > 32 { Ok(false) } else { Err(failed("pedir a autorização de administrador")) }
}

fn sc(arguments: &[&str]) -> bool {
    Command::new(system_folder().join("sc.exe")).args(arguments).output().is_ok_and(|done| done.status.success())
}

/// O serviço corre como SYSTEM: só um executável que um utilizador não possa trocar.
fn installed(exe: &Path) -> bool {
    program_files().is_some_and(|folder| exe.starts_with(folder))
}

/// `windows`: também as janelas de administrador, que se autorizam à parte.
pub fn enable(key: &str, windows: bool) -> Result {
    let key: PublicKey = parse_key(key).ok_or("a chave são 64 algarismos hexadecimais")?;
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let word = if windows { "enable-windows" } else { "enable" };
    if !elevated(&format!("{word} {hex}"))? {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    if !installed(&exe) {
        return Err("corra o bindnet-uac instalado em Program Files".into());
    }
    let what = if windows {
        "responder aos pedidos de autorização (UAC) e usar o rato e o teclado inteiro nas janelas de administrador daqui"
    } else {
        "responder aos pedidos de autorização (UAC) daqui"
    };
    let question = format!(
        "Deixar o computador com esta chave {what}?\n\n{}\n\n\
         Quem a tiver pode tornar-se administrador deste computador. Confirme que o outro computador mostra \
         exatamente a mesma impressão.",
        fingerprint(&key)
    );
    if message(&question, QUESTION) != YES {
        return Ok(());
    }
    let (mut controllers, mut administrators) = (registry::controllers(), registry::windows());
    // O que se acabou de aceitar é o que vale: só os UAC retira-lhe as janelas.
    administrators.retain(|one| windows || *one != key);
    for list in [Some(&mut controllers), windows.then_some(&mut administrators)].into_iter().flatten().filter(|list| !list.contains(&key)) {
        if list.len() >= MAX_CONTROLLERS {
            return Err("já há o máximo de computadores autorizados; desligue e volte a ligar os que usa".into());
        }
        list.push(key);
    }
    registry::keep(&controllers, &administrators)?;
    let command = format!("\"{}\" service", exe.display());
    if !sc(&["query", service::NAME]) && !sc(&["create", service::NAME, "binPath=", &command, "start=", "auto", "obj=", "LocalSystem"]) {
        return Err("não foi possível criar o serviço".into());
    }
    // Já a correr não é falha.
    sc(&["start", service::NAME]);
    log::line(&format!("ligado ({word}) para {}", fingerprint(&key)));
    message("Ligado. Para retirar: bindnet-uac disable", INFORMATION);
    Ok(())
}

pub fn disable() -> Result {
    if !elevated("disable")? {
        return Ok(());
    }
    registry::forget();
    sc(&["stop", service::NAME]);
    sc(&["delete", service::NAME]);
    log::line("desligado");
    message("Desligado: nenhum outro computador responde ao UAC nem mexe nas janelas de administrador daqui.", INFORMATION);
    Ok(())
}

pub fn status() -> Result {
    let controllers = registry::controllers();
    let windows = registry::windows();
    let level = |key| if windows.contains(key) { "UAC e janelas de administrador" } else { "só UAC" };
    let list: Vec<String> = controllers.iter().map(|key| format!("{}\n({})", fingerprint(key), level(key))).collect();
    let text = if list.is_empty() { "Desligado.".into() } else { format!("Ligado para:\n\n{}", list.join("\n\n")) };
    message(&text, if list.is_empty() { ERROR } else { INFORMATION });
    Ok(())
}
