//! O que é novo entre os dois nós, e o que se aceita dele do lado que mostra a janela.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Para o visor daqui (VIEW_INFO): sem barra, só a imagem.
pub const FRAMELESS: &[u8] = br#"{"frameless":true}"#;

const MAX_BYTES: usize = 1024;
const MAX_TITLE: usize = 80;
const MAX_SIDE: u32 = 16384;
/// Entre dois visores pedidos pelo mesmo nó: um pedido repetido não enche o ecrã de janelas.
const PAUSE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    pub width: u32,
    pub height: u32,
    pub title: String,
}

impl Open {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(&Open { title: clean(&self.title), ..*self }).unwrap_or_default()
    }

    pub fn decode(data: &[u8]) -> Option<Open> {
        let open: Open = serde_json::from_slice(data.get(..data.len().min(MAX_BYTES))?).ok()?;
        let fits = |side| (1..=MAX_SIDE).contains(&side);
        (data.len() <= MAX_BYTES && fits(open.width) && fits(open.height)).then(|| Open { title: clean(&open.title), ..open })
    }
}

fn clean(title: &str) -> String {
    title.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect()
}

/// O que o lado que mostra sabe sobre o nó que pede.
#[derive(Clone, Copy, Debug, Default)]
pub struct Welcome {
    /// O acordo deixa-nos controlá-lo e ver o ecrã dele.
    pub mine_to_control: bool,
    pub screen: bool,
    /// Já há um visor dele aberto (ecrã, monitor ou outra janela).
    pub busy: bool,
}

/// Os visores pedidos há pouco.
#[derive(Default)]
pub struct Arrivals(BTreeMap<String, Instant>);

impl Arrivals {
    pub fn admit(&mut self, node: &str, data: &[u8], welcome: Welcome, now: Instant) -> Option<Open> {
        if !welcome.mine_to_control || !welcome.screen || welcome.busy {
            return None;
        }
        let open = Open::decode(data)?;
        if self.0.get(node).is_some_and(|at| now.duration_since(*at) < PAUSE) {
            return None;
        }
        self.0.insert(node.into(), now);
        Some(open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: Welcome = Welcome { mine_to_control: true, screen: true, busy: false };

    #[test]
    fn only_an_agreed_node_opens_one_window_at_a_time() {
        let data = Open { width: 800, height: 600, title: "Notas\n\u{7}".into() }.encode();
        let (mut arrivals, now) = (Arrivals::default(), Instant::now());
        for refused in [Welcome { mine_to_control: false, ..GOOD }, Welcome { screen: false, ..GOOD }, Welcome { busy: true, ..GOOD }] {
            assert_eq!(arrivals.admit("a", &data, refused, now), None);
        }
        assert_eq!(arrivals.admit("a", &data, GOOD, now).unwrap().title, "Notas");
        assert_eq!(arrivals.admit("a", &data, GOOD, now), None);
        assert!(arrivals.admit("a", &data, GOOD, now + PAUSE).is_some());
    }

    #[test]
    fn broken_requests_are_refused() {
        for data in [&b""[..], b"{", b"[]", br#"{"width":0,"height":5}"#, br#"{"width":5,"height":99999}"#, &[b' '; 4096]] {
            assert_eq!(Open::decode(data), None);
        }
        let long = format!(r#"{{"width":1,"height":1,"title":"{}"}}"#, "x".repeat(500));
        assert_eq!(Open::decode(long.as_bytes()).unwrap().title.len(), MAX_TITLE);
    }
}
