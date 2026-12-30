//! Do lado onde a aplicação corre: a janela solta (uma de cada vez) e para onde vai cada gesto.
use super::keys::Keys;
use crate::input::held::is_button;
use crate::wire::frames::{BUTTON, ENTER, HELD, KEY, MOTION, POINTER, SCROLL, TEXT, read_code, read_codes, read_pointer, read_scroll};

/// O que o acordo e o HELLO dizem do nó, perguntado de cada vez: revogado, acaba no gesto seguinte.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    /// Ele pode controlar este computador e ver o ecrã: a janela solta nunca lhe dá mais do que isso.
    pub controls_me: bool,
    pub screen: bool,
    /// Disse que sabe mostrar uma janela solta.
    pub shows_windows: bool,
}

impl Gate {
    fn open(self) -> bool {
        self.controls_me && self.screen && self.shows_windows
    }
}

#[derive(Debug, PartialEq)]
pub enum Gesture {
    /// Posição na janela, de 0 a 1.
    Point(f64, f64),
    Button(u16, bool),
    Scroll(i32, i32),
    Key(u16, bool),
    /// Um HELD só de teclas: não precisa do ponteiro, só do teclado na janela.
    Held,
}

#[derive(Debug, PartialEq)]
pub enum Route {
    /// Segue o caminho de sempre (o ecrã inteiro, pelo controle já acordado).
    Screen,
    Window(isize, Gesture),
    Drop,
}

struct Share {
    node: String,
    /// `None`: já acabou aqui, mas o visor dele ainda não se fechou.
    window: Option<isize>,
    /// Os gestos são do visor. Só quem entra ou anda pela borda (ENTER, MOTION) os leva ao ecrã.
    pointing: bool,
    keys: Keys,
    /// O último sítio que o visor apontou na janela.
    at: Option<(f64, f64)>,
}

#[derive(Default)]
pub struct Origin(Option<Share>);

impl Origin {
    /// Só o arrasto feito neste computador chama isto, com a janela que o sistema disse.
    pub fn start(&mut self, node: &str, window: isize, gate: Gate) -> bool {
        let free = self.0.as_ref().is_none_or(|share| share.window.is_none()) && window != 0 && gate.open();
        if free {
            self.0 = Some(Share { node: node.into(), window: Some(window), pointing: true, keys: Keys::default(), at: None });
        }
        free
    }

    /// O espelho muda de quem o mostra; a janela continua a mesma.
    pub fn switch(&mut self, from: &str, to: &str) {
        if let Some(share) = self.0.as_mut().filter(|share| share.node == from && share.window.is_some()) {
            (share.node, share.pointing, share.keys, share.at) = (to.into(), true, Keys::default(), None);
        }
    }

    /// Onde o visor apontou pela última vez: a roda faz-se lá, mesmo que o ponteiro já tenha saído.
    pub fn pointed(&self) -> Option<(f64, f64)> {
        self.0.as_ref().and_then(|share| share.at)
    }

    /// `Some(None)`: a janela deste nó acabou; o visor dele não passa a ver o ecrã inteiro.
    pub fn window_of(&self, node: &str) -> Option<Option<isize>> {
        self.0.as_ref().filter(|share| share.node == node).map(|share| share.window)
    }

    /// Ele fechou o visor, perdeu-se a ligação ou o acordo: não fica nada.
    pub fn end(&mut self, node: &str) -> bool {
        self.window_of(node).is_some() && self.0.take().is_some()
    }

    /// A janela fechou, foi minimizada ou a pessoa puxou-a de volta: diz a que nó avisar. Até o
    /// visor dele fechar, o que de lá vier é deitado fora.
    pub fn lost(&mut self, window: isize) -> Option<String> {
        let share = self.0.as_mut().filter(|share| share.window == Some(window))?;
        share.window = None;
        Some(share.node.clone())
    }

    pub fn route(&mut self, node: &str, kind: u8, data: &[u8], gate: Gate) -> Route {
        let Some(share) = self.0.as_mut().filter(|share| share.node == node) else { return Route::Screen };
        if matches!(kind, ENTER | MOTION) {
            share.pointing = false;
            return Route::Screen;
        }
        if kind == POINTER {
            share.pointing = true;
        }
        if !matches!(kind, POINTER | BUTTON | SCROLL | KEY | HELD | TEXT) || !share.pointing {
            return Route::Screen;
        }
        let codes = (kind == HELD).then(|| read_codes(data));
        // Sem nada premido é só largar: passa sempre, também depois de a janela acabar.
        if codes.as_ref().is_some_and(Vec::is_empty) {
            share.keys.release();
            return Route::Screen;
        }
        // O gesto era para a janela: recusado, não passa para o ecrã inteiro.
        // Um largar nunca se perde, mesmo recusado ou já sem janela: premido repetia-se sem parar.
        let up = is_release(kind, data);
        let Some(window) = share.window.filter(|_| gate.open()) else { return if up { Route::Screen } else { Route::Drop } };
        let gesture = match kind {
            POINTER => read_pointer(data).map(|(x, y)| Gesture::Point(f64::from(x) / 65535.0, f64::from(y) / 65535.0)),
            BUTTON => read_code(data).map(|(code, down)| Gesture::Button(code, down)),
            SCROLL => read_scroll(data).map(|(dx, dy)| Gesture::Scroll(dx, dy)),
            KEY => read_code(data).filter(|&(code, down)| share.keys.allows(code, down)).map(|(code, down)| Gesture::Key(code, down)),
            // Com botões é um rolar de zero: só se aplica com o ponteiro sobre a janela.
            HELD => codes
                .filter(|codes| share.keys.held(codes.clone()))
                .map(|codes| if codes.into_iter().any(is_button) { Gesture::Scroll(0, 0) } else { Gesture::Held }),
            // Texto ia para quem estivesse em primeiro plano, sem filtro.
            _ => None,
        };
        if let Some(Gesture::Point(x, y)) = gesture {
            share.at = Some((x, y));
        }
        gesture.map_or(Route::Drop, |gesture| Route::Window(window, gesture))
    }
}

/// Largar uma tecla ou um botão.
pub fn is_release(kind: u8, data: &[u8]) -> bool {
    matches!(kind, KEY | BUTTON) && read_code(data).is_some_and(|(_, down)| !down)
}

#[cfg(test)]
mod tests;
