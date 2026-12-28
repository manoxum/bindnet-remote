//! O nome com que o Bindnet se apresenta aos portais. É o da entrada `.desktop` que o programa
//! de secretária escreve ao arrancar.

use std::time::Duration;

const APP: &str = "com.bindnet.Desktop";
const PATIENCE: Duration = Duration::from_secs(2);

pub async fn identify() {
    let Ok(app) = ashpd::AppID::try_from(APP) else { return };
    // Sem registo (portal antigo, entrada em falta ou sem resposta) tudo funciona como antes. O
    // limite é porque o agente não lê a configuração enquanto espera.
    match tokio::time::timeout(PATIENCE, ashpd::register_host_app(app)).await {
        Ok(Ok(())) => {}
        Ok(Err(problem)) => eprintln!("o sistema não registou o nome da aplicação: {problem}"),
        Err(_) => eprintln!("o sistema não respondeu ao registo do nome da aplicação"),
    }
}
