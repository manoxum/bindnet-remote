//! O nome com que o Bindnet se apresenta aos portais. É o da entrada `.desktop` que o programa
//! de secretária escreve ao arrancar.

const APP: &str = "com.bindnet.Desktop";

pub async fn identify() {
    let Ok(app) = ashpd::AppID::try_from(APP) else { return };
    // Sem registo (portal antigo ou entrada em falta) tudo funciona como antes.
    if let Err(problem) = ashpd::register_host_app(app).await {
        eprintln!("o sistema não registou o nome da aplicação: {problem}");
    }
}
