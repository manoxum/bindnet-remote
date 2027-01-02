//! Quem pode desbloquear com um PIN escrito na projeção, e quantas tentativas restam. Nada aqui dá esta autorização: ainda
//! não há por onde a ligar.
use bindnet_uac::PublicKey;
use bindnet_uac::lock::Attempts;

use super::view::{SECRET, stored, write};
use crate::windows::Result;

pub const UNLOCKERS: &str = "Unlock";
const ATTEMPTS: &str = "Attempts";

pub fn unlockers() -> Vec<PublicKey> {
    super::read(UNLOCKERS)
}

/// Ainda agora pode.
pub fn may_unlock(key: &PublicKey) -> bool {
    unlockers().contains(key)
}

pub fn attempts() -> Attempts {
    understood(stored(ATTEMPTS))
}

/// Só começa do zero o que nunca se escreveu; não conseguir ler é não haver mais.
fn understood(kept: Result<Option<Vec<u8>>>) -> Attempts {
    match kept {
        Ok(None) => Attempts::default(),
        Ok(Some(bytes)) => Attempts::read(&bytes),
        Err(_) => Attempts::read(&[]),
    }
}

/// Lê, muda e guarda, sem ninguém pelo meio. Com erro não ficou guardado: quem chama não escreve o PIN.
pub fn change<T>(change: impl FnOnce(&mut Attempts) -> T) -> Result<T> {
    let _turn = super::turn::take()?;
    let before = attempts();
    let mut after = before;
    let done = change(&mut after);
    if after != before {
        write(SECRET, ATTEMPTS, &after.bytes())?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use bindnet_uac::lock::LIMIT;

    use super::*;

    #[test]
    fn doubt_leaves_no_attempts() {
        assert_eq!(understood(Ok(None)).left(), LIMIT);
        assert_eq!(understood(Ok(Some(vec![1, 1]))).left(), LIMIT - 1);
        for bad in [Ok(Some(vec![])), Ok(Some(vec![9, 9])), Err("erro".into())] {
            assert_eq!(understood(bad).left(), 0);
        }
    }
}
