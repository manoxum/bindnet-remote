//! Imagem, som e controle por UDP (QUIC), ao lado de um canal TCP já autenticado: um pacote
//! perdido não atrasa o que vem atrás. O mesmo código serve o computador e o app do celular.
use std::time::Duration;

mod drip;
mod gestures;
pub mod offer;
pub mod phone;
pub mod pictures;
mod run;
pub mod session;
pub mod socket;
mod sound;

pub use run::run;

/// Tipo e conteúdo, como no canal TCP.
pub type Frame = (u8, Vec<u8>);

pub(crate) const VIDEO: u8 = 43;
pub(crate) const AUDIO: u8 = 44;
pub(crate) const SPEAKER: u8 = 47;
pub(crate) const MAX_FRAME: usize = 4 << 20;

/// Uma imagem que se percebe sem as anteriores.
pub fn is_whole(frame: &Frame) -> bool {
    frame.0 == VIDEO && frame.1.first() == Some(&1)
}

/// Quem usa o canal: o que tem para enviar e o que faz com o que chega.
#[allow(async_fn_in_trait)]
pub trait Side {
    /// O próximo gesto ou som. Com `full` não cabem mais gestos agora.
    async fn urgent(&self, full: bool) -> Frame;
    /// A próxima imagem ou, sem nenhuma, o próximo bloco de um ficheiro.
    async fn heavy(&self) -> Frame;
    /// Espera até haver uma imagem completa na fila: a que está a sair já não interessa.
    async fn superseded(&self);
    /// Vai sair esta moldura.
    fn carried(&self, kind: u8, data: &[u8]);
    /// Saíram estes bytes.
    fn moved(&self, bytes: usize);
    fn arrived(&self, kind: u8, data: Vec<u8>, receive: &mut impl FnMut(u8, Vec<u8>));
    /// Tempo sem notícias ao fim do qual se dá por caído.
    fn patience(&self) -> Duration;
    /// Acaba quando alguém manda fechar.
    async fn closing(&self);
    /// Mede o canal até ele se dar por caído.
    async fn ping(&self);
    fn ended(&self);
}
