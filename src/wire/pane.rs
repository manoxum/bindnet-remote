//! O pedido de UAC entre o agente e a janela nativa da projeção, no mesmo computador. Nunca sai daqui para outro nó.

use std::sync::OnceLock;

/// O que a janela mostra do pedido.
#[derive(Clone, PartialEq, Eq)]
pub enum Pane {
    /// Acabou, ou já não se vê.
    Gone,
    Picture {
        number: u32,
        /// Há quantos segundos se vê este pedido, mesmo que a ligação tenha caído a meio.
        age: u8,
        width: u16,
        height: u16,
        /// A palavra combinada ao ligar: prova à pessoa que isto é do Bindnet.
        word: String,
        /// Azul, verde e vermelho de cada ponto, linha a linha.
        pixels: Vec<u8>,
    },
    /// A identidade do outro computador mudou.
    Identity,
    /// O sinal parou depois de a pessoa responder.
    Unknown,
    /// O outro não aceitou: mudou alguma coisa, é preciso olhar outra vez.
    Again,
    /// Alguém mexeu no outro computador: daqui só se recusa.
    Local,
}

const GONE: u8 = 0;
const PICTURE: u8 = 1;
const IDENTITY: u8 = 2;
const UNKNOWN: u8 = 3;
const AGAIN: u8 = 4;
const LOCAL: u8 = 5;

/// Uma palavra, não um texto.
pub const LONGEST_WORD: usize = 40;

/// Por onde a janela do próprio programa recebe a chave dela: o ambiente do processo, e nunca o endereço, que também vai
/// para o navegador.
pub const WINDOW_KEY: &str = "BINDNET_WINDOW_KEY";
const READY: u8 = 0;

/// A chave desta execução do agente; vazia se não houve acaso para a fazer, e então nenhuma janela serve.
pub fn window_key() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut key = [0; 24];
        getrandom::fill(&mut key).map_or_else(|_| String::new(), |()| key.iter().map(|byte| format!("{byte:02x}")).collect())
    })
}

/// O que a janela manda ao abrir: sabe mostrar pedidos, e é a que o agente abriu.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn ready(key: &str) -> Vec<u8> {
    [&[READY], key.as_bytes()].concat()
}

pub fn is_ready(data: &[u8]) -> bool {
    let key = window_key();
    !key.is_empty() && data.split_first() == Some((&READY, key.as_bytes()))
}

impl Pane {
    pub fn write(&self) -> Vec<u8> {
        match self {
            Self::Gone => vec![GONE],
            Self::Identity => vec![IDENTITY],
            Self::Unknown => vec![UNKNOWN],
            Self::Again => vec![AGAIN],
            Self::Local => vec![LOCAL],
            Self::Picture { number, age, width, height, word, pixels } => {
                [&[PICTURE][..], &number.to_be_bytes(), &[*age], &width.to_be_bytes(), &height.to_be_bytes(), &[word.len() as u8], word.as_bytes(), pixels]
                    .concat()
            }
        }
    }

    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub fn read(data: &[u8]) -> Option<Self> {
        let (kind, rest) = data.split_first()?;
        if *kind == PICTURE {
            let (number, rest) = rest.split_first_chunk()?;
            let (age, rest) = rest.split_first()?;
            let (width, rest) = rest.split_first_chunk()?;
            let (height, rest) = rest.split_first_chunk()?;
            let (length, rest) = rest.split_first()?;
            let (word, pixels) = rest.split_at_checked(usize::from(*length))?;
            let (number, width, height) = (u32::from_be_bytes(*number), u16::from_be_bytes(*width), u16::from_be_bytes(*height));
            let right = width > 0 && height > 0 && pixels.len() == usize::from(width) * usize::from(height) * 3;
            let word = std::str::from_utf8(word).ok()?.to_owned();
            return right.then(|| Self::Picture { number, age: *age, width, height, word, pixels: pixels.to_vec() });
        }
        rest.is_empty().then_some(())?;
        Some(match *kind {
            GONE => Self::Gone,
            IDENTITY => Self::Identity,
            UNKNOWN => Self::Unknown,
            AGAIN => Self::Again,
            LOCAL => Self::Local,
            _ => return None,
        })
    }
}

/// Não se escreve o que um pedido mostra, nem a palavra.
impl std::fmt::Debug for Pane {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str(match self {
            Self::Gone => "Gone",
            Self::Picture { .. } => "Picture",
            Self::Identity => "Identity",
            Self::Unknown => "Unknown",
            Self::Again => "Again",
            Self::Local => "Local",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_and_nothing_else_is() {
        let picture = Pane::Picture { number: 7, age: 9, width: 2, height: 1, word: "maçã".into(), pixels: vec![1, 2, 3, 4, 5, 6] };
        for pane in [Pane::Gone, Pane::Identity, Pane::Unknown, Pane::Again, Pane::Local, picture.clone()] {
            assert_eq!(Pane::read(&pane.write()), Some(pane));
        }
        let whole = picture.write();
        for cut in 0..whole.len() {
            assert_eq!(Pane::read(&whole[..cut]), None, "cortado em {cut}");
        }
        assert_eq!(Pane::read(&[&whole[..], &[0]].concat()), None);
        assert_eq!((Pane::read(&[9]), Pane::read(&[GONE, 1])), (None, None));
    }
}
