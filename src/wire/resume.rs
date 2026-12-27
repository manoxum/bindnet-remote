//! O anúncio de que o controle passou para este canal, e a partir de que gesto.

/// Vai antes de HELD. Quem não o conhece ignora-o.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resume {
    /// Diferente em cada arranque de quem envia: os números recomeçam.
    pub epoch: u64,
    /// Quantas vezes já trocou de canal: um anúncio atrasado não desfaz outro mais novo.
    pub turn: u32,
    /// Número do primeiro gesto que vem a seguir.
    pub first: u64,
}

pub fn resume(resume: Resume) -> Vec<u8> {
    [&resume.epoch.to_be_bytes()[..], &resume.turn.to_be_bytes(), &resume.first.to_be_bytes()].concat()
}

pub fn read_resume(data: &[u8]) -> Option<Resume> {
    let (epoch, rest) = data.split_first_chunk::<8>()?;
    let (turn, first) = rest.split_first_chunk::<4>()?;
    Some(Resume { epoch: u64::from_be_bytes(*epoch), turn: u32::from_be_bytes(*turn), first: u64::from_be_bytes(first.try_into().ok()?) })
}
