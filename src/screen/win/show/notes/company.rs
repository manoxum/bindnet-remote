//! Por onde vem a imagem e quem mais está no outro computador: a linha de baixo dos comandos, e o aviso de quando
//! ele está ocupado.
use serde::Deserialize;

use super::scene::{Scene, told};
use crate::wire::crowd::read_crowd;

const SEATED: &str = "Está alguém a usá-lo. Quem está no computador tem prioridade";

/// Conteúdo de PATH: o meio e a latência dele, se já foi medida.
#[derive(Deserialize)]
struct Path {
    by: String,
    ms: Option<u32>,
}

#[derive(Default)]
pub struct Company {
    path: String,
    people: usize,
    seated: bool,
    /// O que se diz por uns segundos.
    pub busy: String,
}

impl Company {
    pub fn path(&mut self, data: &[u8]) {
        let Ok(Path { by, ms }) = serde_json::from_slice(data) else { return };
        self.path = match ms {
            None => by,
            Some(0) => format!("{by} · menos de 1 ms"),
            Some(ms) => format!("{by} · {ms} ms"),
        };
    }

    /// Diz se há um aviso novo: o último gesto foi recusado, ou alguém acabou de se sentar lá.
    pub fn crowd(&mut self, data: &[u8]) -> bool {
        let Some(crowd) = read_crowd(data) else { return false };
        self.people = crowd.people.len();
        let sat = crowd.seated && !std::mem::replace(&mut self.seated, crowd.seated);
        let refused = !crowd.refused.is_empty();
        if refused {
            self.busy = crowd.refused;
        } else if sat {
            self.busy = SEATED.into();
        }
        refused || sat
    }

    pub fn line(&self) -> String {
        let people = if self.people > 1 { format!("{} pessoas", self.people) } else { String::new() };
        let line = [self.path.as_str(), people.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        if line.is_empty() { "Neste monitor".into() } else { line }
    }

    pub fn scene(&self) -> Scene {
        Scene { badge: Some("\u{e77b}"), ..told(&self.busy) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crowd(people: usize, seated: bool, refused: &str) -> Vec<u8> {
        let people = vec![serde_json::json!({ "name": "Sala", "color": "#2f5bd8" }); people];
        serde_json::json!({ "people": people, "seated": seated, "refused": refused }).to_string().into_bytes()
    }

    #[test]
    fn the_line_says_the_way_and_how_many() {
        let mut company = Company::default();
        assert_eq!(company.line(), "Neste monitor");
        company.path(br#"{"by":"USB","ms":1}"#);
        assert_eq!(company.line(), "USB · 1 ms");
        company.crowd(&crowd(3, false, ""));
        company.path(br#"{"by":"USB","ms":0}"#);
        assert_eq!(company.line(), "USB · menos de 1 ms · 3 pessoas");
        (company.path(br#"{"by":"Rede local"}"#), company.path(b"{}"));
        company.crowd(&crowd(1, false, ""));
        assert_eq!(company.line(), "Rede local");
    }

    #[test]
    fn someone_there_is_said_once_and_a_refusal_comes_first() {
        let mut company = Company::default();
        assert!(!company.crowd(&crowd(1, false, "")));
        assert!(company.crowd(&crowd(1, true, "")));
        assert_eq!(company.scene().title, "Está alguém a usá-lo");
        assert!(!company.crowd(&crowd(2, true, "")));
        assert!(company.crowd(&crowd(1, true, "Está outra pessoa a escrever.")));
        assert_eq!(company.scene().title, "Está outra pessoa a escrever");
    }
}
