//! O que chegou dos outros há pouco: o sistema volta a anunciá-lo, e não é uma cópia da pessoa.
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use tokio::time::Instant;

/// O que se escreve aqui a mando de um nó volta a ser anunciado pelo sistema.
const ECHO: Duration = Duration::from_secs(20);
/// Um gestor de cópias que volta a gravar a imagem muda-lhe os bytes, mas não o tamanho.
const REWRITTEN: Duration = Duration::from_secs(4);

/// O que chegou dos outros há pouco, e a vez da última cópia feita aqui.
#[derive(Default)]
pub struct Shared {
    pub(super) turn: u64,
    pub(super) came: VecDeque<(u64, Option<[u8; 8]>, Instant)>,
}

/// Uma quebra de linha muda de sistema para sistema.
pub(super) fn text_mark(text: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    text.bytes().filter(|byte| *byte != b'\r').for_each(|byte| byte.hash(&mut hash));
    hash.finish()
}

/// A largura e a altura, como vêm no PNG.
pub(super) fn sides(png: &[u8]) -> Option<[u8; 8]> {
    png.get(16..24)?.try_into().ok()
}

impl Shared {
    fn note(&mut self, mark: u64, sides: Option<[u8; 8]>) {
        self.came.truncate(7);
        self.came.push_front((mark, sides, Instant::now()));
    }

    pub(in crate::hub::clipboard) fn came_text(&mut self, text: &str) {
        self.note(text_mark(text), None);
    }

    pub(in crate::hub::clipboard) fn came_picture(&mut self, png: &[u8], mark: u64) {
        self.note(mark, sides(png));
    }

    /// Só agora ficou escrito: o aviso do sistema ainda vem aí.
    pub(in crate::hub::clipboard) fn written(&mut self) {
        if let Some(last) = self.came.front_mut() {
            last.2 = Instant::now();
        }
    }

    /// Uma cópia que não é eco volta a deixar seguir o que chegou antes dela, se for copiado outra vez.
    pub(super) fn echoes(&mut self, mark: u64, size: Option<[u8; 8]>) -> bool {
        let same = |(came, sides, at): &(u64, Option<[u8; 8]>, Instant)| {
            at.elapsed() < ECHO && *came == mark || size.is_some() && *sides == size && at.elapsed() < REWRITTEN
        };
        let echo = self.came.iter().any(same);
        if !echo {
            self.came.clear();
        }
        echo
    }
}
