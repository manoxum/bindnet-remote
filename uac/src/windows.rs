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
        // Lançados pelo serviço, já como SYSTEM, na secretária do UAC e na da pessoa.
        ["helper", consent] => consent.parse().map_err(|_| "processo inválido".into()).and_then(helper::prompt),
        ["windows"] => helper::windows(),
        ["enable", key] => setup::enable(key, false),
        ["enable-windows", key] => setup::enable(key, true),
        ["disable"] => setup::disable(),
        ["status"] => setup::status(),
        _ => Err("uso: bindnet-uac enable CHAVE | enable-windows CHAVE | disable | status".into()),
    };
    match done {
        Ok(()) => 0,
        Err(problem) => {
            log::line(&format!("falhou: {problem}"));
            if !matches!(words.first(), Some(&"service" | &"helper" | &"windows")) {
                system::message(&problem, system::ERROR);
            }
            1
        }
    }
}

pub type Result<T = ()> = std::result::Result<T, String>;
