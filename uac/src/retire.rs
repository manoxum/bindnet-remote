//! Retirar o que se autorizou: tudo quando o acordo acaba, ou só uma parte quando a pessoa o escolhe. O pedido não é assinado:
//! qualquer programa da pessoa o pode fazer, e por isso só tira. Dar continua a exigir o código na janela elevada.
use crate::identity::PublicKey;

/// O que se pede e a chave.
pub const RETIRE_SIZE: usize = 1 + 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Taken {
    All = 1,
    /// Ver e responder aos UAC.
    View,
    Unlock,
}

impl Taken {
    const EACH: [Self; 3] = [Self::All, Self::View, Self::Unlock];
}

pub fn retire(key: &PublicKey, what: Taken) -> Vec<u8> {
    [&[what as u8][..], key].concat()
}

/// O que retirar e a quem; `None` para tudo o resto.
pub fn retired(message: &[u8]) -> Option<(Taken, PublicKey)> {
    let (mark, key) = message.split_first()?;
    Some((Taken::EACH.into_iter().find(|what| *what as u8 == *mark)?, key.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_these_messages_of_this_size() {
        for what in Taken::EACH {
            let message = retire(&[7; 32], what);
            assert_eq!((message.len(), retired(&message)), (RETIRE_SIZE, Some((what, [7; 32]))));
            for wrong in [&message[..32], &[&message[..], &[0]].concat()] {
                assert_eq!(retired(wrong), None);
            }
        }
        for wrong in [&[][..], &[1], &[[0].as_slice(), &[7; 32]].concat(), &[[4].as_slice(), &[7; 32]].concat()] {
            assert_eq!(retired(wrong), None);
        }
    }
}
