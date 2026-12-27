//! Com placa e sem ela. Só no Linux este computador ganha a saída «Bindnet» e uma por nó. No
//! Windows e no macOS isso pede um controlador instalado no sistema: ligar o som envia uma
//! cópia do que toca aqui, que continua a ouvir-se também aqui.
use super::Sound;
use crate::sound::group;

pub(super) const HAS_CARD: bool = cfg!(target_os = "linux");

impl Sound {
    /// O som sai pela placa «Bindnet», escolhida aqui ou nas definições do sistema; sem placa,
    /// vale a escolha da pessoa.
    pub fn on(&self) -> bool {
        if HAS_CARD { self.found.current == group::NAME } else { self.wanted.enabled }
    }

    /// Uma placa sem ninguém a usá-la não envia nada; uma cópia enviava sempre, por isso só a
    /// recebe quem a pessoa quer.
    pub(super) fn allows(&self, node: &str) -> bool {
        HAS_CARD || self.copies(node)
    }

    fn copies(&self, node: &str) -> bool {
        self.wanted.enabled && self.reaches(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::SoundGroup;

    #[test]
    fn a_copy_goes_only_where_it_was_asked() {
        let mut sound = Sound::default();
        assert!(!sound.copies("n1"), "o som não sai daqui sem a pessoa o ligar");
        sound.choose(SoundGroup { enabled: true, ..SoundGroup::default() });
        assert!(sound.copies("n1"));
        sound.choose(SoundGroup { enabled: true, nodes: vec!["n2".into()], ..SoundGroup::default() });
        assert!(!sound.copies("n1") && sound.copies("n2"));
    }
}
