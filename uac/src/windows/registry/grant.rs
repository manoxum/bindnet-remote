//! Dar e tirar o que se autorizou a uma chave, sem mexer nas outras. Dar só o faz a janela elevada.
use bindnet_uac::{Grant, MAX_CONTROLLERS, PublicKey, Taken};

use super::unlock::UNLOCKERS;
use super::view::{FAR, VIEWERS};
use crate::windows::Result;

/// Esta chave fica com o que se escolheu na janela, e só com isso. As outras não mudam.
pub fn admit(key: PublicKey, grant: Grant) -> Result {
    let _turn = super::turn::take()?;
    let lists = [(FAR, grant.far), (UNLOCKERS, grant.unlock), (VIEWERS, grant.view)];
    let after = lists.iter().map(|(list, on)| with(super::read(list), &key, *on)).collect::<Result<Vec<_>>>()?;
    // Primeiro o que se tira: uma falha a meio nunca deixa mais do que se escolheu.
    for now in [false, true] {
        for ((list, on), keys) in lists.iter().zip(&after) {
            if *on == now {
                super::write(list, keys)?;
            }
        }
    }
    Ok(())
}

/// Tira só a esta o que se pediu; acabado o acordo, tudo. `false`: já não o tinha.
pub fn withdraw(key: &PublicKey, what: Taken) -> Result<bool> {
    let _turn = super::turn::take()?;
    let lists: &[&str] = match what {
        Taken::All => &[UNLOCKERS, VIEWERS, FAR],
        Taken::View => &[VIEWERS, FAR],
        Taken::Unlock => &[UNLOCKERS],
    };
    let mut taken = false;
    for list in lists {
        let before = super::read(list);
        if before.contains(key) {
            super::write(list, &with(before, key, false)?)?;
            taken = true;
        }
    }
    Ok(taken)
}

fn with(mut keys: Vec<PublicKey>, key: &PublicKey, on: bool) -> Result<Vec<PublicKey>> {
    keys.retain(|one| one != key);
    if on {
        if keys.len() >= MAX_CONTROLLERS {
            return Err("já há o máximo de computadores autorizados; retire o acesso e volte a ligar os que usa".into());
        }
        keys.push(*key);
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_one_changes_and_there_is_a_limit() {
        let some = || vec![[1; 32], [2; 32], [3; 32]];
        assert_eq!(with(some(), &[2; 32], false).unwrap(), [[1; 32], [3; 32]]);
        assert_eq!(with(some(), &[2; 32], true).unwrap(), [[1; 32], [3; 32], [2; 32]]);
        let full: Vec<PublicKey> = (0..MAX_CONTROLLERS).map(|at| [at as u8; 32]).collect();
        assert!(with(full.clone(), &[99; 32], true).is_err());
        assert!(with(full.clone(), &[0; 32], true).is_ok() && with(full, &[99; 32], false).is_ok());
    }
}
