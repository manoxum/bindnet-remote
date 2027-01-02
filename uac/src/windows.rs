mod helper;
mod inject;
mod log;
mod observe;
mod pipe;
mod registry;
mod service;
mod setup;
mod spawn;
mod system;

use setup::Level;

pub fn run(arguments: &[String]) -> i32 {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["service"] => service::run(),
        // Lançados pelo serviço, já como SYSTEM, na secretária do UAC e na da pessoa.
        ["helper", consent, ref again @ ..] if matches!(again, [] | ["again"]) => {
            consent.parse().map_err(|_| "processo inválido".into()).and_then(|consent| helper::prompt(consent, !again.is_empty()))
        }
        ["windows"] => helper::windows(),
        ["lock"] => helper::lock(),
        ["unlock"] => helper::unlock(),
        ["enable", key] => setup::enable(key, Level::Prompt),
        ["enable-windows", key] => setup::enable(key, Level::Window),
        ["enable-full", key] => setup::enable(key, Level::Full),
        ["enable-view"] => setup::view::enable(),
        ["allow-pin"] => setup::view::revive(),
        ["disable"] => setup::disable(),
        ["status"] => setup::status(),
        _ => Err("uso: bindnet-uac enable CHAVE | enable-windows CHAVE | enable-full CHAVE | enable-view | allow-pin | disable | status".into()),
    };
    match done {
        Ok(()) => 0,
        Err(problem) => {
            log::once(&format!("falhou: {problem}"));
            if !matches!(words.first(), Some(&"service" | &"helper" | &"windows" | &"lock" | &"unlock")) {
                system::message(&problem, system::ERROR);
            }
            1
        }
    }
}

pub type Result<T = ()> = std::result::Result<T, String>;
