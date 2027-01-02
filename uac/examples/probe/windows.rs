//! `probe run` (administrador) cria o serviço temporário; este lança `probe capture` como SYSTEM.
//! Os pedaços comuns e o lançamento são os do ajudante, sem lhes mexer.
mod capture;
mod consent;
mod folder;
mod grab;
mod install;
mod report;
mod service;
#[allow(dead_code)]
#[path = "../../src/windows/spawn.rs"]
mod spawn;
mod states;
#[allow(dead_code)]
#[path = "../../src/windows/system.rs"]
mod system;
mod window;

pub type Result<T = ()> = std::result::Result<T, String>;

pub fn run(arguments: &[String]) -> i32 {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["run"] => install::run("capture", None),
        ["run", "states"] => install::run("states", None),
        ["run", "menu", guide] => install::run("menu", Some(guide)),
        ["service", "capture"] => service::run("capture"),
        ["service", "states"] => service::run("states"),
        ["service", "menu"] => service::run("menu"),
        ["capture"] => capture::run(),
        ["states"] => states::run(),
        ["menu"] => states::menu::run(),
        _ => Err("uso: probe run [states | menu <guião>] (numa consola de administrador)".into()),
    };
    match done {
        Ok(()) => 0,
        Err(problem) => {
            eprintln!("falhou: {problem}");
            // Lançados sem consola: fica no registo do ensaio.
            if matches!(words.first(), Some(&"service" | &"capture" | &"states" | &"menu")) {
                report::line(&format!("falhou: {problem}"));
            }
            1
        }
    }
}
