//! Quem está a ver e a controlar o mesmo computador, e onde anda o cursor de cada um.
use serde::{Deserialize, Serialize};

/// Mais do que isto não cabe num ecrã nem no limite de pessoas.
pub const MAX_PEOPLE: usize = 32;
const MAX_NAME: usize = 80;
const CURSOR: usize = 6;

/// Tem o rato ou o teclado do computador neste momento.
pub const ACTING: u8 = 1;
/// O que ele escrever vai para a janela da frente.
pub const TYPING: u8 = 2;
/// Só mexe o rato por passos: não se sabe onde está.
pub const NOWHERE: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    /// Número curto, igual ao dos cursores; vale até à próxima lista.
    pub id: u8,
    pub name: String,
    /// `#rrggbb`.
    pub color: String,
    /// Falso: só vê.
    pub controls: bool,
}

/// Conteúdo de CROWD.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crowd {
    pub people: Vec<Person>,
    /// Quem recebe esta lista.
    pub me: u8,
    /// Há mais do que um a controlar: cada um passa a ter o seu cursor.
    pub shared: bool,
    /// A pessoa sentada ao computador está a usá-lo.
    pub seated: bool,
    /// Porque não se fez o último gesto de quem recebe.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub refused: String,
}

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Vem de outro nó e vai parar a uma página: só passa o que se sabe desenhar.
pub fn read_crowd(data: &[u8]) -> Option<Crowd> {
    let crowd: Crowd = serde_json::from_slice(data).ok()?;
    let known = |person: &Person| is_color(&person.color) && person.name.len() <= MAX_NAME;
    (crowd.people.len() <= MAX_PEOPLE && crowd.refused.len() <= 4 * MAX_NAME && crowd.people.iter().all(known)).then_some(crowd)
}

/// Nome que cabe na lista, cortado sem partir uma letra.
pub fn short(name: &str) -> String {
    name.chars().scan(0, |size, letter| (*size + letter.len_utf8() <= MAX_NAME).then(|| (*size += letter.len_utf8(), letter).1)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub id: u8,
    /// De 0 a 65535 no ecrã visto.
    pub x: u16,
    pub y: u16,
    pub flags: u8,
}

/// Conteúdo de CURSORS: `id (u8), x (u16), y (u16), marcas (u8)` por pessoa.
pub fn cursors(all: &[Cursor]) -> Vec<u8> {
    all.iter().flat_map(|one| [&[one.id][..], &one.x.to_be_bytes(), &one.y.to_be_bytes(), &[one.flags]].concat()).collect()
}

pub fn read_cursors(data: &[u8]) -> Option<Vec<Cursor>> {
    let whole = data.len().is_multiple_of(CURSOR) && data.len() <= MAX_PEOPLE * CURSOR;
    let read = |one: &[u8]| Cursor { id: one[0], x: u16::from_be_bytes([one[1], one[2]]), y: u16::from_be_bytes([one[3], one[4]]), flags: one[5] };
    whole.then(|| data.chunks_exact(CURSOR).map(read).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_lists_do_not_reach_the_page() {
        let person = Person { id: 1, name: "Sala".into(), color: "#2f5bd8".into(), controls: true };
        let good = Crowd { people: vec![person.clone()], me: 1, shared: true, ..Crowd::default() };
        assert_eq!(read_crowd(&serde_json::to_vec(&good).unwrap()), Some(good));
        for (name, color) in [("Sala", "red;background:url(x)"), ("Sala", "#12345é"), ("Sala", "#12345"), (&*"n".repeat(200), "#2f5bd8")] {
            let bad = Crowd { people: vec![Person { name: name.into(), color: color.into(), ..person.clone() }], ..Crowd::default() };
            assert_eq!(read_crowd(&serde_json::to_vec(&bad).unwrap()), None, "{name} {color}");
        }
        assert_eq!(read_crowd(&serde_json::to_vec(&Crowd { people: vec![person; 33], ..Crowd::default() }).unwrap()), None);
        for data in [&b""[..], b"[]x", b"{\"people\":3}", &[0xff; 40]] {
            assert_eq!(read_crowd(data), None);
        }
        // Um campo de uma versão mais nova não estorva.
        assert!(read_crowd(br#"{"new":1,"me":2}"#).is_some_and(|crowd| crowd.me == 2));
    }

    #[test]
    fn broken_cursors_are_refused_whole() {
        let one = Cursor { id: 3, x: 65535, y: 1, flags: ACTING | TYPING };
        assert_eq!(read_cursors(&cursors(&[one, one])), Some(vec![one, one]));
        assert_eq!(read_cursors(&[]), Some(vec![]));
        for size in [1, 5, 7, 33 * CURSOR, 4 << 20] {
            assert_eq!(read_cursors(&vec![0; size]), None, "{size}");
        }
    }

    #[test]
    fn long_names_are_cut_between_letters() {
        assert_eq!(short("Sala"), "Sala");
        assert_eq!(short(&"ç".repeat(60)).len(), 80);
    }
}
