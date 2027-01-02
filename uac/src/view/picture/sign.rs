//! O que se diz a quem vê sem ser imagem: um só byte, que não repete nenhum dos de `stream.rs`.

pub(super) const OVER: u8 = 4;
pub(super) const REFUSED: u8 = 5;
pub(super) const LOCAL: u8 = 6;

/// O pedido fechou: sem esta mensagem, quem vê lê «não se sabe o resultado».
pub fn over() -> Vec<u8> {
    vec![OVER]
}

/// O último clique não contou: o pedido já não é o que se viu.
pub fn refused() -> Vec<u8> {
    vec![REFUSED]
}

/// Alguém mexeu no outro computador: a partir daqui só se responde lá, ou se recusa com a Esc.
pub(in crate::view) fn local() -> Vec<u8> {
    vec![LOCAL]
}
