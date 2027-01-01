//! Nos ensaios em Windows a porta não regista nenhum destino de arrasto nem lê o tema do sistema.
use crate::input::edge::Area;
use crate::wire::frames::Side;

pub struct Catch;

impl Catch {
    pub fn open(_: Side, _: Area) -> Option<Catch> {
        None
    }

    pub fn step(&mut self, dragging: bool) -> bool {
        dragging
    }
}

pub fn light() -> bool {
    true
}
