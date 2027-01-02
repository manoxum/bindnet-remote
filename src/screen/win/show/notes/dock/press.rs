//! Os botões da doca: o número com que cada um chega à janela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    End = 1,
    Refuse,
    Sound,
    How,
    Again,
    /// Responder a um pedido de UAC aqui, ou deixá-lo para o outro computador.
    Answer,
    There,
    Understood,
    /// Passar a ver e responder daqui aos pedidos desse Windows.
    Link,
}

impl Press {
    pub fn of(code: usize) -> Option<Press> {
        let all = [Press::End, Press::Refuse, Press::Sound, Press::How, Press::Again, Press::Answer, Press::There, Press::Understood, Press::Link];
        all.into_iter().find(|press| *press as usize == code)
    }
}
