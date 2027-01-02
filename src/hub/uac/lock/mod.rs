//! Desbloquear um Windows a partir da projeção (docs/SoT/lock-view.md): o PIN escreve-se em quem controla e vai cifrado até ao
//! `bindnet-uac`. Até ao ensaio nenhum computador diz `unlocks`, e nada disto se abre.
mod ends;
pub mod here;
mod mine;

pub use here::Unlocking;
pub use mine::Bolt;

#[cfg(test)]
thread_local! {
    /// O que chegou para o ajudante do Windows.
    pub static ASKED: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(vec![]) };
    /// As ligações dos testes não têm endereço: dizem à parte se são de perto.
    pub static NEAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
