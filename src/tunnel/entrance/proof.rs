use hmac::{Hmac, Mac};
use sha2::Sha256;

pub const PANEL: &str = "painel";
pub const AGENT: &str = "agente";

/// Uma conversa: a chave e tudo o que os dois já disseram, com um número ao acaso de cada um. Uma
/// prova não serve para outra ligação, nem a de um lado para o outro.
pub struct Talk {
    pub key: [u8; 32],
    pub asked: Vec<u8>,
}

impl Talk {
    fn mac(&self, side: &str, extra: &[u8]) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.key).expect("HMAC aceita qualquer tamanho");
        for part in [b"bindnet-entrance-v1:", side.as_bytes(), &self.asked, extra] {
            mac.update(part);
        }
        mac
    }

    pub fn proves(&self, side: &str, proof: &[u8]) -> bool {
        self.mac(side, &[]).verify_slice(proof).is_ok()
    }

    /// A resposta (sim ou não, ou os meios), assinada: o painel confia nela para dizer por que
    /// meio chegou um pedido.
    pub fn answer(&self, said: u8) -> Vec<u8> {
        let said = [said];
        [&said[..], &self.mac(AGENT, &said).finalize().into_bytes()].concat()
    }

    #[cfg(test)]
    pub fn sign(&self, side: &str) -> Vec<u8> {
        self.mac(side, &[]).finalize().into_bytes().to_vec()
    }
}
