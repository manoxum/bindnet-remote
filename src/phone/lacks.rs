//! O que falta num celular para se deixar controlar sem cabo, dito à pessoa.
use crate::wire::messages::Greeting;

/// Só para um celular a que se chega e que daqui se pode controlar. `lacks` vem do HELLO dele; sem
/// HELLO, ou com um app que não o diga, sabe-se só que não deixa.
pub fn text(greeting: Option<&Greeting>) -> Option<&'static str> {
    if greeting.is_some_and(|greeting| greeting.accepts) {
        return None;
    }
    Some(match greeting.map(|greeting| greeting.lacks.as_str()) {
        Some("accessibility") => "Para o controlar sem cabo falta ligar a Acessibilidade no celular: abra lá o Bindnet, em «Deixar controlar».",
        Some("switch") => "Para o controlar sem cabo ligue «Deixar controlar» no Bindnet do celular.",
        _ => "O celular não está a deixar controlar sem cabo: abra lá o Bindnet e veja «Deixar controlar».",
    })
}

#[cfg(test)]
mod tests {
    use super::text;
    use crate::wire::messages::Greeting;

    #[test]
    fn says_what_is_missing_and_never_repeats_what_it_received() {
        let said = |json: &str| text(Some(&serde_json::from_str::<Greeting>(json).unwrap()));
        assert!(said(r#"{"lacks":"accessibility"}"#).is_some_and(|text| text.contains("Acessibilidade")));
        assert_eq!(said(r#"{"accepts":true}"#), None);
        assert_eq!(said(r#"{"lacks":"<b>outra coisa</b>"}"#), said("{}"));
        assert_eq!(text(None), said("{}"));
        assert_ne!(said(r#"{"lacks":"switch"}"#), said("{}"));
    }
}
