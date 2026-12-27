//! Por que meios cada sessão pode passar. Cada nó decide o que aceita; usa-se o que os dois
//! aceitam.
use crate::wire::frames::{BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, ENTER, HELD, KEY, LEAVE, MOTION, POINTER, SCROLL, SHOW_MONITOR, SPEAKER, TEXT, VIEW};
use crate::wire::messages::ViewRequest;

/// Os nomes que o painel e os outros nós usam (`Medium::kind`).
const NAMES: [&str; 4] = ["gateway", "network", "usb", "bluetooth"];

/// Conjunto de meios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Media(u8);

impl Media {
    pub const ALL: Media = Media(0b1111);
    /// Sem escolha feita, nada passa pela internet.
    const NEARBY: Media = Media(0b1110);

    /// `None` se a lista não diz nada: vem de uma versão sem esta escolha.
    fn read(names: &[String]) -> Option<Media> {
        (!names.is_empty()).then(|| Media(NAMES.iter().enumerate().filter(|(_, name)| names.iter().any(|n| n == *name)).map(|(at, _)| 1 << at).sum()))
    }

    /// O que se aceita neste computador, segundo o painel.
    pub fn mine(names: &[String]) -> Media {
        Media::read(names).unwrap_or(Media::NEARBY)
    }

    /// O que o outro nó disse aceitar.
    pub fn theirs(names: &[String]) -> Media {
        Media::read(names).unwrap_or(Media::ALL)
    }

    pub fn has(self, kind: &str) -> bool {
        NAMES.iter().position(|name| *name == kind).is_some_and(|at| self.0 & (1 << at) != 0)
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
            KEY | BUTTON | MOTION | POINTER | SCROLL | ENTER | LEAVE | HELD | TEXT | CLIPBOARD | CLIPBOARD_REQUEST => Some(Session::Control),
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

    pub fn both(self, other: Rules) -> Rules {
        Rules { control: Media(self.control.0 & other.control.0), display: Media(self.display.0 & other.display.0) }
    }
}
