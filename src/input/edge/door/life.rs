//! A vida da zona de largar, sem sistema. Uma regra: há destino enquanto o círculo «Enviar para»
//! está à vista com um arrasto de ficheiros. O dono é a porta; o centro só responde ao que ela
//! pergunta, e uma recusa dele não mexe na zona. Os passos são os do relógio da porta (30 ms).

/// Passos que a zona e o círculo ainda ficam quando o sistema deve um aviso (largado ou saído).
pub const GRACE: u32 = 33;
/// Passos entre duas perguntas ao centro, com o arrasto no extremo e sem resposta.
pub const AGAIN: u32 = 17;
/// Passos sem o arrasto sair até o Escape se repetir (menos de `GRACE` no total).
pub const RETRY: u32 = 8;

#[derive(Clone, Copy, Default)]
pub struct Seen {
    /// O arrasto está dentro da zona, e traz ficheiros do disco.
    pub over: bool,
    pub files: bool,
    /// Saiu dela.
    pub left: bool,
    pub at_edge: bool,
    /// Já vai uma travessia por referência: não se pergunta outra vez.
    pub carrying: bool,
    /// O que o centro respondeu: nada, ou se é para apanhar.
    pub answer: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    /// Perguntar ao centro o que fazer no extremo.
    Ask,
    /// Cancelar o arrasto daqui, para o levar.
    Cancel,
    /// Já saiu cancelado: entregar os ficheiros.
    Caught,
}

#[derive(Default)]
pub struct Life {
    over: bool,
    cancelled: bool,
    done: bool,
    wait: u32,
    late: u32,
    /// Passos desde o primeiro Escape.
    since: u32,
}

impl Life {
    pub fn step(&mut self, seen: Seen) -> Act {
        self.over = seen.over;
        self.wait = self.wait.saturating_sub(1);
        if self.done {
            return Act::Nothing;
        }
        if self.cancelled {
            self.done = seen.left && seen.files;
            if self.done {
                return Act::Caught;
            }
            // Ainda cá dentro: o Escape não fez nada, e sem outro o arrasto ficava por levar.
            self.since += 1;
            let again = seen.over && self.since < GRACE && self.since.is_multiple_of(RETRY);
            return if again { Act::Cancel } else { Act::Nothing };
        }
        if !(seen.over && seen.files && seen.at_edge) {
            return Act::Nothing;
        }
        match seen.answer {
            Some(true) => {
                self.cancelled = true;
                Act::Cancel
            }
            None if !seen.carrying && self.wait == 0 => {
                self.wait = AGAIN;
                Act::Ask
            }
            _ => Act::Nothing,
        }
    }

    /// Largado na zona, ou levado por ela.
    pub fn finish(&mut self) {
        self.done = true;
    }

    /// A zona (e o círculo com ela) ainda é precisa? `wanted`: a porta quer o círculo à vista.
    pub fn stays(&mut self, wanted: bool) -> bool {
        if wanted {
            self.late = 0;
            return true;
        }
        self.late += 1;
        !self.done && (self.over || self.cancelled) && self.late < GRACE
    }

    /// Porque é que se destrói, para o registo.
    pub fn why(&self) -> &'static str {
        match () {
            _ if self.done && self.cancelled => "o arrasto foi apanhado",
            _ if self.done => "largado",
            _ if self.cancelled && self.over => "o Escape não cancelou o arrasto",
            _ if self.late >= GRACE => "o sistema não disse como o arrasto acabou",
            _ => "o círculo saiu",
        }
    }
}

/// O rato empurra uma borda: `(fica cá, perguntar ao centro)`. `zone`: a porta desse lado tem a
/// zona aberta; `strip`: os lados com faixa aberta por empurrão; `aimed`: os lados com quem receba.
pub fn holds(zone: bool, strip: u8, aimed: u8, bit: u8, carrying: bool, quiet: bool, button: bool) -> (bool, bool) {
    match () {
        _ if carrying || !button => (false, false),
        _ if zone => (true, false),
        _ if strip != 0 => (strip & bit != 0, false),
        _ if quiet || aimed & bit == 0 => (false, false),
        _ => (true, true),
    }
}

#[cfg(test)]
mod tests;
