//! Windows como origem: ver o arrasto, apanhar a janela, assinalá-la e levar-lhe os gestos.
pub mod buttons;
mod curtain;
mod drag;
mod inject;
mod lift;
mod mark;
pub mod portal;
mod side;
mod watch;
mod window;

pub use drag::cursor;
pub use inject::Target;
pub use lift::{fetch, lift_cancel, lifts, put, skeleton};
pub use mark::Mark;
pub use watch::{keeps, pressed, remote_button, shoved, start, targets, tell, why_kept};
pub use window::{out_of_reach, picture};

pub use super::system::Moved;
