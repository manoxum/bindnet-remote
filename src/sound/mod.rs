//! O som deste computador nos outros nós e o deles aqui.
mod card;
pub mod group;
pub mod outputs;
mod player;

pub use card::{Card, hear, name_of};
pub use outputs::{Found, Output};
pub use player::Player;
