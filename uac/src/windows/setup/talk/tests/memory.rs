//! O que o processo elevado guardava, aqui só na memória.
use bindnet_uac::Identity;

use super::*;

pub struct Memory {
    pub own: PublicKey,
    pub tries: Tries,
    pub kept: usize,
    pub admitted: Vec<(PublicKey, Grant)>,
    pub strangers: usize,
}

impl Vault for Memory {
    fn identity(&mut self) -> Result<PublicKey> {
        Ok(self.own)
    }
    fn tries(&mut self) -> Result<Tries> {
        Ok(self.tries.clone())
    }
    fn keep(&mut self, tries: &Tries) -> Result {
        (self.tries, self.kept) = (tries.clone(), self.kept + 1);
        Ok(())
    }
    fn admit(&mut self, key: PublicKey, grant: Grant) -> Result {
        self.admitted.push((key, grant));
        Ok(())
    }
    fn ours(&mut self, session: Option<u32>) -> bool {
        assert_eq!(session, own_session(), "o canal diz de que sessão é quem entrou");
        let stranger = self.strangers > 0;
        self.strangers = self.strangers.saturating_sub(1);
        !stranger
    }
}

pub const BOTH: Grant = Grant { view: true, far: false, unlock: true, stopped: false };

pub fn key() -> PublicKey {
    Identity::generate().unwrap().0.public()
}

pub fn memory() -> Memory {
    Memory { own: key(), tries: Tries::default(), kept: 0, admitted: vec![], strangers: 0 }
}
