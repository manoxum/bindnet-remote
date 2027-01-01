//! O conteúdo metido em tamanhos fixos, para o agente não tirar nada do tamanho das mensagens.
use super::{MAX_PIECE, MAX_REPLY, Role};

/// Os tamanhos em que o ajudante fala, com o comprimento verdadeiro cifrado lá dentro: pelo tamanho certo, o agente
/// adivinhava o que muda na imagem.
const STEPS: [usize; 4] = [1024, 4096, 16 * 1024, 2 + MAX_PIECE];

/// O conteúdo com o seu comprimento e zeros até ao tamanho fixo; `None`: é grande demais.
pub(super) fn padded(role: Role, content: &[u8]) -> Option<Vec<u8>> {
    let (mut body, most) = match role {
        Role::Helper => ((content.len() as u16).to_be_bytes().to_vec(), MAX_PIECE),
        Role::Viewer => (vec![content.len() as u8], MAX_REPLY),
    };
    if content.len() > most {
        return None;
    }
    body.extend_from_slice(content);
    let size = if role == Role::Viewer { 1 + MAX_REPLY } else { STEPS.into_iter().find(|step| *step >= body.len())? };
    body.resize(size, 0);
    Some(body)
}

/// O tamanho serve para o que este lado recebe?
pub(super) fn sized(role: Role, size: usize) -> bool {
    if role == Role::Helper { size == 1 + MAX_REPLY } else { STEPS.contains(&size) }
}

/// O que vem dentro do tamanho fixo; o que sobra tem de ser zero.
pub(super) fn content(role: Role, body: &[u8]) -> Option<Vec<u8>> {
    let (length, rest) = match role {
        Role::Helper => body.split_first().map(|(one, rest)| (usize::from(*one), rest))?,
        Role::Viewer => body.split_first_chunk::<2>().map(|(two, rest)| (usize::from(u16::from_be_bytes(*two)), rest))?,
    };
    let (content, over) = rest.split_at_checked(length)?;
    over.iter().all(|byte| *byte == 0).then(|| content.to_vec())
}
