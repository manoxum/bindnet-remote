//! «Deixar outro computador ver e controlar esta janela?», à pessoa sentada na origem. Aviso em
//! vermelho, recusar por defeito, prazo curto que recusa. Sem como perguntar, a resposta é não.

/// Segundos para responder.
pub const DEADLINE: u64 = 20;
pub const HEADLINE: &str = "ATENÇÃO: outro computador quer controlar uma janela deste";

/// Os nomes vêm de fora: entram sem poderem mudar o aviso.
#[derive(Clone, Debug)]
pub struct Question {
    pub to: String,
    pub from: String,
    pub window: String,
}

impl Question {
    pub fn body(&self) -> String {
        let clean = |text: &str| text.chars().filter(|c| !c.is_control()).take(80).collect::<String>();
        let (to, from, window) = (clean(&self.to), clean(&self.from), clean(&self.window));
        format!(
            "O computador «{to}» vai passar a VER e a CONTROLAR, com rato e teclado, a janela «{window}» deste computador. \
             O pedido veio de «{from}».\n\nVale só para esta janela e só enquanto durar o espelho. Se não sabe o que é, recuse."
        )
    }
}

#[cfg(all(target_os = "linux", not(test)))]
pub async fn ask(question: Question) -> bool {
    let body = question.body().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let text = format!("<span foreground='#e01b24' size='x-large' weight='bold'>{HEADLINE}</span>\n\n{body}");
    let mut program = tokio::process::Command::new("zenity");
    program.args(["--question", "--default-cancel", "--icon=dialog-warning", "--title=Bindnet: ATENÇÃO", "--width=560"]);
    program.args(["--ok-label=Aceitar", "--cancel-label=Recusar", &format!("--timeout={DEADLINE}"), &format!("--text={text}")]);
    program.kill_on_drop(true).status().await.is_ok_and(|status| status.success())
}

/// Os textos vão pelo ambiente: o programa é sempre o mesmo.
#[cfg(all(windows, not(test)))]
pub async fn ask(question: Question) -> bool {
    let mut program = crate::phone::adb::command("powershell");
    program.args(["-NoProfile", "-NonInteractive", "-Command", include_str!("dialog.ps1")]);
    program.env("BINDNET_HEADLINE", HEADLINE).env("BINDNET_BODY", question.body()).env("BINDNET_SECONDS", DEADLINE.to_string());
    program.kill_on_drop(true).status().await.is_ok_and(|status| status.success())
}

/// Os ensaios respondem eles (`Event::Consented`); no macOS não há origem.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub async fn ask(_question: Question) -> bool {
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use super::Question;

    #[test]
    fn says_who_and_what_and_takes_no_tricks_from_names() {
        let body = Question { to: "Sala\n\u{7}".into(), from: "Portátil".into(), window: "x".repeat(500) }.body();
        assert!(body.contains("«Sala»") && body.contains("CONTROLAR") && body.contains("só enquanto durar"));
        assert!(body.len() < 600);
    }
}
