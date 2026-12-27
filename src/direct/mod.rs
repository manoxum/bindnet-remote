//! Internet direta: os dois nós apresentam-se por um gateway, que só leva ROUTES, e ligam-se um ao
//! outro. O gateway pode fechar a seguir; sem caminho direto fica ele, se a sessão o aceitar.
mod attempt;
mod guard;
mod rendezvous;
#[cfg(test)]
mod tests;

pub use attempt::MEDIUM;
pub use guard::Guard;
pub use rendezvous::{Rendezvous, Site};
