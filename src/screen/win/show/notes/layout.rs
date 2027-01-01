//! Onde fica cada coisa na doca, em píxeis do monitor. Puro: o tamanho do texto vem de quem o mede.
use super::ask;
use super::scene::{Look, Scene, Size, clock};

/// Esquerda, cima, direita e fundo.
pub type Place = [i32; 4];

/// As letras: tamanho a 96 pontos e peso.
pub const TITLE: (i32, i32) = (24, 600);
pub const LINE: (i32, i32) = (17, 600);
pub const NAME: (i32, i32) = (15, 600);
pub const SMALL: (i32, i32) = (13, 400);
pub const TEXT: (i32, i32) = (15, 400);
pub const CLOCK: (i32, i32) = (58, 500);
pub const PUSH: (i32, i32) = (14, 600);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub height: i32,
    /// O canto do orbe e o lado dele.
    pub orb: [i32; 3],
    pub clock: Place,
    pub title: Place,
    pub note: Place,
    pub buttons: Vec<Place>,
    /// A imagem de um pedido de UAC e, fora dela, a prova.
    pub picture: Place,
    pub proof: Place,
}

impl Plan {
    /// O botão neste ponto.
    pub fn button(&self, (x, y): (i32, i32)) -> Option<usize> {
        self.buttons.iter().position(|[left, top, right, bottom]| (*left..*right).contains(&x) && (*top..*bottom).contains(&y))
    }
}

/// O que a doca ocupa a 96 pontos.
pub fn height(size: Size) -> i32 {
    match size {
        Size::Deck | Size::Note => 77,
        Size::Sheet => 164,
    }
}

/// `size`: o monitor.
pub fn plan(scene: &Scene, size: (i32, i32), dots: i32, measure: impl Fn(&str, (i32, i32)) -> i32) -> Plan {
    let unit = |size: i32| size * dots / 96;
    if let Some(sheet) = &scene.ask {
        return ask::layout::plan(scene, sheet, size, &unit, &measure);
    }
    let (width, tall) = (size.0, unit(height(scene.size)));
    let room = Room { width, tall, unit: &unit };
    match scene.size {
        Size::Deck => room.deck(scene),
        Size::Note => room.note(scene, &measure),
        Size::Sheet => room.sheet(scene, &measure),
    }
}

struct Room<'a> {
    width: i32,
    tall: i32,
    unit: &'a dyn Fn(i32) -> i32,
}

impl Room<'_> {
    /// O título e o apoio, um por cima do outro, a meio da altura.
    fn words(&self, left: i32, right: i32, (title, note): (i32, i32), noted: bool) -> (Place, Place) {
        let u = self.unit;
        let (title, note) = (u(title), if noted { u(note) } else { 0 });
        let top = (self.tall - title - note) / 2;
        ([left, top, right.max(left), top + title], [left, top + title, right.max(left), top + title + note])
    }

    fn deck(&self, scene: &Scene) -> Plan {
        let u = self.unit;
        let (orb, tool, middle) = (u(62), u(78), self.width / 2);
        let (top, bottom) = (u(12), self.tall - u(6));
        let last = scene.buttons.len().saturating_sub(1);
        // O primeiro à esquerda do orbe, os outros à direita, e o de encerrar na ponta.
        let place = |at: usize| match at {
            _ if at == last => self.width - u(14) - tool,
            0 => middle - orb / 2 - u(8) - tool,
            _ => middle + orb / 2 + u(8) + tool * (at as i32 - 1),
        };
        let (title, note) = self.words(u(20), middle - orb / 2 - u(16) - tool, (22, 20), true);
        Plan {
            height: self.tall,
            orb: [middle - orb / 2, self.tall - orb - u(3), orb],
            title,
            note,
            buttons: (0..scene.buttons.len()).map(|at| [place(at), top, place(at) + tool, bottom]).collect(),
            ..Plan::default()
        }
    }

    fn note(&self, scene: &Scene, measure: &dyn Fn(&str, (i32, i32)) -> i32) -> Plan {
        let u = self.unit;
        let (orb, gap) = (u(67), u(16));
        let most = self.width - u(40) - orb - gap;
        let words = measure(&scene.title, LINE).max(measure(&scene.note, SMALL)).min(most);
        let left = (self.width - orb - gap - words) / 2;
        let (title, note) = self.words(left + orb + gap, left + orb + gap + words + u(2), (25, 20), !scene.note.is_empty());
        Plan { height: self.tall, orb: [left, (self.tall - orb) / 2, orb], title, note, ..Plan::default() }
    }

    fn sheet(&self, scene: &Scene, measure: &dyn Fn(&str, (i32, i32)) -> i32) -> Plan {
        let u = self.unit;
        let wide = self.width.min(u(1056));
        let (left, right) = ((self.width - wide) / 2 + u(24), (self.width + wide) / 2 - u(24));
        let (orb, gap) = (u(128), u(26));
        let (push, tall, between) = (u(178), u(40), u(10));
        let count = scene.buttons.iter().filter(|button| !matches!(button.look, Look::Tool(..))).count() as i32;
        let from = (self.tall - count * tall - (count - 1).max(0) * between) / 2;
        let buttons = (0..count).map(|at| [right - push, from + at * (tall + between), right, from + at * (tall + between) + tall]).collect();
        let text = left + orb + gap;
        let time = scene.clock.map_or(0, |seconds| measure(&clock(seconds), CLOCK) + gap);
        let end = right - if count > 0 { push + gap } else { 0 };
        // O apoio tem lugar para três linhas: os nomes dos computadores podem ser longos.
        let lines = (measure(&scene.note, TEXT) / (end - text - time).max(1) + 1).min(3);
        let (title, note) = self.words(text + time, end, (34, 21 * lines), true);
        Plan { height: self.tall, orb: [left, (self.tall - orb) / 2, orb], clock: [text, 0, text + time, self.tall], title, note, buttons, ..Plan::default() }
    }
}
