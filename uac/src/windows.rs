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

pub fn run(arguments: &[String]) -> i32 {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["service"] => service::run(),
        // Lançado pelo serviço, já como SYSTEM, na secretária do UAC.
        ["helper", consent] => consent.parse().map_err(|_| "processo inválido".into()).and_then(helper::run),
        ["enable", key] => setup::enable(key),
        ["disable"] => setup::disable(),
        ["status"] => setup::status(),
        _ => Err("uso: bindnet-uac enable CHAVE | disable | status".into()),
    };
    match done {
        Ok(()) => 0,
        Err(problem) => {
            log::line(&format!("falhou: {problem}"));
            if !matches!(words.first(), Some(&"service" | &"helper")) {
                system::message(&problem, system::ERROR);
            }
            1
        }
    }
}

pub type Result<T = ()> = std::result::Result<T, String>;
