//! Onde o GNOME põe cada monitor: os daqui, pela grelha, e o monitor extra.
mod arrange;
mod cell;
mod intact;
pub mod jumps;
mod place;

pub use arrange::apply;
pub use intact::{claim, spoil};
pub use place::{Rect, beside, notice, turn};
