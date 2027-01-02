//! Ligar e desligar, à frente do computador e com UAC. Desligado por omissão: sem chave em HKLM
//! e sem serviço, nada disto corre.
mod talk;
pub mod view;
mod window;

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

/// O que se autoriza; cada nível inclui os anteriores.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Level {
    Prompt,
    Window,
    /// E o ecrã bloqueado.
    Full,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Prompt => "enable",
            Self::Window => "enable-windows",
            Self::Full => "enable-full",
        }
    }

    fn question(self, print: &str) -> String {
        let (what, risk) = match self {
            Self::Prompt => ("responder aos pedidos de autorização (UAC) daqui", "Quem a tiver pode tornar-se administrador deste computador."),
            Self::Window => (
                "responder aos pedidos de autorização (UAC) e usar o rato e o teclado inteiro nas janelas de administrador daqui",
                "Quem a tiver pode tornar-se administrador deste computador.",
            ),
            Self::Full => (
                "responder aos pedidos de autorização (UAC), mexer nas janelas de administrador e usar o ECRÃ BLOQUEADO daqui",
                "O outro computador poderá escrever o PIN ou a senha e abrir a sessão, mesmo sem ninguém à frente deste, \
                 e tornar-se administrador dele.",
            ),
        };
        format!(
            "Deixar o computador com esta chave {what}?\n\n{print}\n\nSó vale quando se entra aqui com o rato pela borda do ecrã. Dentro da projeção, por agora, só se aborta um pedido.\n\n{risk} Confirme que o outro computador mostra exatamente a mesma impressão."
        )
    }
}

pub fn enable(key: &str, level: Level) -> Result {
    let key: PublicKey = parse_key(key).ok_or("a chave são 64 algarismos hexadecimais")?;
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let word = level.word();
    if !elevated(&format!("{word} {hex}"))? {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    if !installed(&exe) {
        return Err("corra o bindnet-uac instalado em Program Files".into());
    }
    if message(&level.question(&fingerprint(&key)), QUESTION) != YES {
        return Ok(());
    }
    let (mut controllers, mut administrators, mut locks) = (registry::controllers(), registry::windows(), registry::locks());
    // O que se acabou de aceitar é o que vale: um nível mais baixo retira-lhe os de cima.
    for (list, from) in [(&mut controllers, Level::Prompt), (&mut administrators, Level::Window), (&mut locks, Level::Full)] {
        if level < from {
            list.retain(|one| *one != key);
        } else if !list.contains(&key) {
            if list.len() >= MAX_CONTROLLERS {
                return Err("já há o máximo de computadores autorizados; desligue e volte a ligar os que usa".into());
            }
            list.push(key);
        }
    }
    registry::keep(&controllers, &administrators, &locks)?;
    serve(&exe)?;
    log::line(&format!("ligado ({word}) para {}", fingerprint(&key)));
    message(
        "Ligado, para quem entra com o rato pela borda do ecrã. Quem vê e responde dentro da projeção não muda. Para retirar: bindnet-uac disable",
        INFORMATION,
    );
    Ok(())
}

/// O serviço que lança o ajudante em cada pedido.
fn serve(exe: &Path) -> Result {
    let command = format!("\"{}\" service", exe.display());
    if !sc(&["query", service::NAME]) && !sc(&["create", service::NAME, "binPath=", &command, "start=", "auto", "obj=", "LocalSystem"]) {
        return Err("não foi possível criar o serviço".into());
    }
    // Já a correr não é falha.
    sc(&["start", service::NAME]);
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
    message("Desligado: nenhum outro computador responde ao UAC, mexe nas janelas de administrador nem usa o ecrã bloqueado daqui.", INFORMATION);
    Ok(())
}

pub fn status() -> Result {
    let controllers = registry::controllers();
    let (windows, locks) = (registry::windows(), registry::locks());
    let level = |key| match () {
        _ if locks.contains(key) => "UAC, janelas de administrador e ecrã bloqueado",
        _ if windows.contains(key) => "UAC e janelas de administrador",
        _ => "só UAC",
    };
    let viewers = registry::viewers();
    let mut list: Vec<String> = controllers.iter().map(|key| format!("{}\n({})", fingerprint(key), level(key))).collect();
    list.extend(viewers.iter().map(|key| format!("{}\n(ver e responder na projeção)", fingerprint(key))));
    let text = if list.is_empty() { "Desligado.".into() } else { format!("Ligado para:\n\n{}", list.join("\n\n")) };
    message(&text, if list.is_empty() { ERROR } else { INFORMATION });
    Ok(())
}
