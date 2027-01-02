//! O que este rato fez dentro da janela que mostra outro computador: só serve para saber se acabou de
//! largar um arrasto na porta de uma borda.
use std::time::Duration;

use tokio::time::Instant;

use crate::input::edge::{Area, door};
use crate::input::keys;
use crate::wire::frames::{BUTTON, KEY, LEAVE, POINTER, Side, read_code, read_pointer};

/// Entre largar e o nó o dizer.
const FRESH: Duration = Duration::from_secs(5);
/// Menos do que isto, em parte do ecrã, foi um clique.
const DRAGGED: f64 = 0.01;
/// Folga, em píxeis, para o arredondamento da posição do rato.
const SLACK: f64 = 4.0;
/// A janela pode dizer que o rato saiu antes de se saber que ele passou a borda.
const LEFT: Duration = Duration::from_millis(500);
/// O ecrã vem dito pelo outro lado: por pequeno que o diga, a porta não passa de um sexto dele.
const SMALLEST: u32 = 720;

/// Até esta distância da borda, em píxeis, o que se arrasta pode ser uma barra de deslocamento (34 com a escala a 200 %).
const BAR: f64 = 36.0;

type Point = (f64, f64);

/// Um arrasto: onde começou, e até onde o rato andou para a esquerda, para cima, para a direita e para baixo.
#[derive(Clone, Copy)]
struct Path {
    from: Point,
    least: Point,
    most: Point,
}

#[derive(Default)]
pub(super) struct Pull {
    at: Point,
    pressed: Option<Path>,
    dropped: Option<(Path, Point, Instant)>,
    /// O rato saiu da janela ainda com o botão premido.
    left: Option<(Path, Instant)>,
}

impl Pull {
    pub fn follow(&mut self, kind: u8, data: &[u8]) {
        match kind {
            POINTER => {
                if let Some((x, y)) = read_pointer(data) {
                    self.at = (f64::from(x) / 65535.0, f64::from(y) / 65535.0);
                    if let Some(path) = &mut self.pressed {
                        path.least = (path.least.0.min(self.at.0), path.least.1.min(self.at.1));
                        path.most = (path.most.0.max(self.at.0), path.most.1.max(self.at.1));
                    }
                }
            }
            BUTTON => match read_code(data) {
                Some((code, true)) if primary(code) => {
                    (self.pressed, self.dropped, self.left) = (Some(Path { from: self.at, least: self.at, most: self.at }), None, None);
                }
                Some((code, false)) if primary(code) => {
                    let far = |path: &Path| (path.from.0 - self.at.0).abs().max((path.from.1 - self.at.1).abs()) > DRAGGED;
                    self.dropped = self.pressed.take().filter(far).map(|path| (path, self.at, Instant::now()));
                }
                _ => {}
            },
            LEAVE => self.left = self.pressed.take().map(|path| (path, Instant::now())).or(self.left),
            // Desistiu: o que soltar a seguir já não é um arrasto.
            KEY if matches!(read_code(data), Some((keys::ESCAPE, true))) => (self.pressed, self.left) = (None, None),
            _ => {}
        }
    }

    /// Largou-se agora, na porta desse lado de um ecrã de `size` píxeis, um arrasto que veio de fora dela? Vale uma vez.
    ///
    /// Uma barra de deslocamento anda sempre encostada à borda, e largá-la a meio não é dar ficheiros a ninguém: o
    /// que começou tão perto dela tem de ter passado mais para dentro do que a porta. Um ícone da primeira coluna
    /// começa mais longe, e pode ir a direito.
    pub fn dropped_at(&mut self, side: Side, size: (u32, u32)) -> bool {
        let found = self.just_dropped(side, size);
        self.dropped = None;
        found
    }

    /// Ainda com o botão premido, o arrasto está nessa porta?
    pub fn at_door(&self, side: Side, size: (u32, u32)) -> bool {
        let path = self.pressed.or(self.left.filter(|left| left.1.elapsed() < LEFT).map(|left| left.0));
        path.is_some_and(|path| through(path, self.at, side, size))
    }

    /// O rato saiu da janela com o botão premido: o largar pode nunca cá chegar, e já não é com ela.
    pub fn forget(&mut self) {
        (self.pressed, self.left, self.dropped) = (None, None, None);
    }

    /// O ponteiro está agora nessa porta, venha donde vier.
    pub fn over_door(&self, side: Side, size: (u32, u32)) -> bool {
        in_door(self.at, side, size)
    }

    pub fn just_dropped(&self, side: Side, size: (u32, u32)) -> bool {
        self.dropped.is_some_and(|(path, at, since)| since.elapsed() < FRESH && through(path, at, side, size))
    }
}

/// A que distância de cada borda de um ecrã de `size` píxeis está o ponto.
fn depth(side: Side, (x, y): Point, size: (u32, u32)) -> f64 {
    let (width, height) = (f64::from(size.0.max(SMALLEST)), f64::from(size.1.max(SMALLEST)));
    match side {
        Side::Left => x * width,
        Side::Right => (1.0 - x) * width,
        Side::Top => y * height,
        Side::Bottom => (1.0 - y) * height,
    }
}

fn inside((x, y): Point, side: Side, size: (u32, u32)) -> bool {
    let (width, height) = (f64::from(size.0.max(SMALLEST)), f64::from(size.1.max(SMALLEST)));
    door::within_by(Area { x: 0.0, y: 0.0, width, height }, side, (x * width, y * height), SLACK)
}

/// Na porta desse lado. Num canto, o outro lado não escolhe: só conta a borda mais próxima.
fn in_door(at: Point, side: Side, size: (u32, u32)) -> bool {
    let all = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    let nearest = all.into_iter().min_by(|a, b| depth(*a, at, size).total_cmp(&depth(*b, at, size)));
    nearest == Some(side) && inside(at, side, size)
}

/// Um arrasto com este caminho, agora em `at`, veio de fora da porta desse lado e está nela?
fn through(path: Path, at: Point, side: Side, size: (u32, u32)) -> bool {
    let deepest = depth(side, path.least, size).max(depth(side, path.most, size));
    let bar = depth(side, path.from, size) <= BAR && deepest <= door::LONG / 2.0 + SLACK;
    in_door(at, side, size) && !inside(path.from, side, size) && !bar
}

fn primary(code: u16) -> bool {
    code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1
}
