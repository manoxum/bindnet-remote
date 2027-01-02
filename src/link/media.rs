//! Por que meios cada sessão pode passar. Cada nó decide o que aceita; usa-se o que os dois
//! aceitam.
use crate::wire::frames::{
    BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, CROWD, CURSORS, ENTER, HELD, KEY, LEAVE, MOTION, POINTER, SCROLL, SENT_HOME, SHOW_MONITOR, SPEAKER, TEXT, UAC,
    UAC_ANSWER, UAC_ENROL, UAC_GESTURE, UAC_VIEW, UNLOCK_PIN, UNLOCK_TOLD, VIEW,
};
use crate::wire::messages::ViewRequest;

/// Os nomes que o painel e os outros nós usam (`Medium::kind`).
const NAMES: [&str; 5] = ["gateway", "network", "usb", "bluetooth", "p2p"];

/// Conjunto de meios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Media(u8);

impl Media {
    pub const ALL: Media = Media(0b11111);
    /// Uma versão sem estas listas também não sabe abrir a internet direta.
    const OLD: Media = Media(0b01111);
    /// Sem escolha feita, nada passa pelo gateway.
    const USUAL: Media = Media(0b11110);

    /// `None` se a lista não diz nada: vem de uma versão sem esta escolha.
    fn read(names: &[String]) -> Option<Media> {
        (!names.is_empty()).then(|| Media(NAMES.iter().enumerate().filter(|(_, name)| names.iter().any(|n| n == *name)).map(|(at, _)| 1 << at).sum()))
    }

    /// O que se aceita neste computador, segundo o painel.
    pub fn mine(names: &[String]) -> Media {
        Media::read(names).unwrap_or(Media::USUAL)
    }

    /// O que o outro nó disse aceitar.
    pub fn theirs(names: &[String]) -> Media {
        Media::read(names).unwrap_or(Media::OLD)
    }

    pub fn has(self, kind: &str) -> bool {
        NAMES.iter().position(|name| *name == kind).is_some_and(|at| self.0 & (1 << at) != 0)
    }

    /// O número de um meio, como vai na resposta ao painel. Um desconhecido conta como gateway.
    pub fn bit(kind: &str) -> u8 {
        1 << NAMES.iter().position(|name| *name == kind).unwrap_or(0)
    }

    pub fn without(self, kind: &str) -> Media {
        Media(NAMES.iter().enumerate().filter(|(_, name)| **name != kind).map(|(at, _)| self.0 & (1 << at)).sum())
    }

    pub fn names(self) -> Vec<String> {
        NAMES.iter().filter(|name| self.has(name)).map(|name| name.to_string()).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Session {
    /// Rato, teclado, área de transferência e ver o ecrã principal.
    Control,
    /// Monitor extra.
    Display,
}

impl Session {
    pub fn of_view(request: &ViewRequest) -> Session {
        if request.extend { Session::Display } else { Session::Control }
    }

    /// A sessão a que pertence uma mensagem; `None` se serve às duas.
    pub fn of(kind: u8, data: &[u8]) -> Option<Session> {
        match kind {
            KEY | BUTTON | MOTION | POINTER | SCROLL | ENTER | LEAVE | HELD | TEXT | CLIPBOARD | CLIPBOARD_REQUEST | UAC | UAC_GESTURE | UAC_VIEW
            | UAC_ANSWER | UAC_ENROL | UNLOCK_PIN | UNLOCK_TOLD => Some(Session::Control),
            CROWD | CURSORS | SENT_HOME => Some(Session::Control),
            SHOW_MONITOR | SPEAKER => Some(Session::Display),
            VIEW => serde_json::from_slice(data).ok().map(|request| Session::of_view(&request)),
            _ => None,
        }
    }
}

/// Os meios das duas sessões.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub control: Media,
    pub display: Media,
}

impl Rules {
    pub const ALL: Rules = Rules { control: Media::ALL, display: Media::ALL };

    /// O outro nó antes de se apresentar.
    pub const UNKNOWN: Rules = Rules { control: Media::OLD, display: Media::OLD };

    pub fn only(media: Media) -> Rules {
        Rules { control: media, display: media }
    }

    pub fn of(&self, session: Session) -> Media {
        match session {
            Session::Control => self.control,
            Session::Display => self.display,
        }
    }

    pub fn either(&self) -> Media {
        Media(self.control.0 | self.display.0)
    }

    /// Um canal por este meio pode abrir? O gateway também apresenta a internet direta.
    pub fn opens(&self, kind: &str) -> bool {
        self.either().has(kind) || kind == "gateway" && self.either().has("p2p")
    }

    pub fn both(self, other: Rules) -> Rules {
        Rules { control: Media(self.control.0 & other.control.0), display: Media(self.display.0 & other.display.0) }
    }
}
