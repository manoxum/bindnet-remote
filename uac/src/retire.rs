//! Retirar a autorização de ver quando o acordo acaba. O pedido não é assinado: qualquer programa da pessoa o pode fazer, e
//! por isso só tira. Dar continua a exigir o código na janela elevada.
use crate::identity::PublicKey;

const RETIRE: u8 = 1;
/// O que se pede e a chave.
pub const RETIRE_SIZE: usize = 1 + 32;

pub fn retire(key: &PublicKey) -> Vec<u8> {
    [&[RETIRE][..], key].concat()
}

/// A chave a retirar; `None` para tudo o resto.
pub fn retired(message: &[u8]) -> Option<PublicKey> {
    message.strip_prefix(&[RETIRE]).and_then(|key| key.try_into().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_message_of_this_size() {
        let message = retire(&[7; 32]);
        assert_eq!((message.len(), retired(&message)), (RETIRE_SIZE, Some([7; 32])));
        let other = [&[2][..], &[7; 32]].concat();
        for wrong in [&[][..], &[RETIRE], &message[..32], &[&message[..], &[0]].concat(), &other] {
            assert_eq!(retired(wrong), None);
        }
    }
}
