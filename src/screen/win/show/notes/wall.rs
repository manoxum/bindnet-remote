//! O outro tem um UAC ou o bloqueio à frente: o que a faixa diz e o que daqui se pode fazer.
use super::Notes;
use super::timing::{WALL_READY_TIMER, WALL_TIMER};
use crate::screen::win::show::link::Link;
use crate::wire::frames::{UAC_LINK, UAC_REFUSE};

/// O que a faixa está a dizer.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Say {
    #[default]
    Unseen,
    Asked,
    Refusing,
    Kept,
    /// Pediu-se para passar a ver daqui.
    Linking,
}

/// O ajudante não aceita nada nos primeiros instantes de um pedido; e quanto se espera pelo efeito.
const READY: u32 = 1000;
const ANSWER: u32 = 3000;

#[derive(Clone, Default, PartialEq)]
pub struct Wall {
    pub open: bool,
    pub(super) say: Say,
    /// O computador onde se responde.
    there: String,
    /// Se há «Abortar pedido», e se já se pode carregar.
    pub refusable: bool,
    pub ready: bool,
    /// Se daqui se pode pedir para ver e responder a estes pedidos.
    pub linkable: bool,
}

impl Wall {
    pub fn new(title: &str) -> Wall {
        Wall { there: visible(title), ..Wall::default() }
    }

    pub fn there(&self) -> &str {
        &self.there
    }

    pub fn linking(&self) -> bool {
        self.say == Say::Linking
    }

    /// O título e a explicação.
    pub fn words(&self) -> [String; 2] {
        let there = &self.there;
        match self.say {
            Say::Unseen => [
                "Responda no outro computador".into(),
                format!("O {there} pede uma autorização ou está bloqueado. Para abortar pedidos daqui, autorize lá este computador."),
            ],
            Say::Asked => [
                "Responda no outro computador".into(),
                format!(
                    "O {there} pede autorização de administrador. Daqui só o pode abortar; para aceitar, responda lá ou entre com o rato pela borda do ecrã."
                ),
            ],
            Say::Refusing => ["A abortar o pedido…".into(), format!("À espera de que {there} o feche.")],
            Say::Linking => [
                "Continue no Bindnet".into(),
                format!("Responda no {there} a este pedido e permita lá este computador, em «Permissões». O código aparece no Bindnet daqui."),
            ],
            Say::Kept => ["O pedido continua aberto".into(), format!("{there} não aceitou abortar. Responda lá, ou autorize lá este computador.")],
        }
    }
}

/// O nome vem de fora: sem a marca dos visores nem outros carateres que não se veem, e curto.
pub fn visible(title: &str) -> String {
    let hidden = |letter: char| {
        letter.is_control()
            || matches!(letter, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
    };
    title.chars().filter(|letter| !hidden(*letter)).take(40).collect()
}

impl Notes {
    /// O agente repete-o enquanto durar; 0 acaba-o.
    pub(super) fn unseen(&mut self, seconds: u8, link: &Link) {
        self.stop(WALL_TIMER);
        if seconds > 0 {
            self.wall.open = true;
            self.start(WALL_TIMER, u32::from(seconds.min(60)) * 1000);
        } else if self.wall.open {
            self.stop(WALL_READY_TIMER);
            self.wall = Wall { linkable: self.wall.linkable, ..Wall::new(&self.wall.there) };
            // A imagem que ficou é a do ecrã seguro, preta, até algo mudar lá.
            link.view(Some("fim do ecrã seguro"));
            self.ask.nothing_there();
        }
    }

    /// Se há um pedido que daqui se pode recusar; repete-se, e só conta quando muda.
    pub(super) fn may_refuse(&mut self, may: bool) {
        if may == self.wall.refusable {
            return;
        }
        self.stop(WALL_READY_TIMER);
        (self.wall.say, self.wall.refusable, self.wall.ready) = (if may { Say::Asked } else { Say::Unseen }, may, false);
        if may {
            self.start(WALL_READY_TIMER, READY);
        }
    }

    /// Passou o primeiro instante, ou o pedido de abortar ficou sem efeito.
    pub(super) fn may_press(&mut self) {
        if self.wall.say == Say::Refusing {
            self.wall.say = Say::Kept;
        }
        self.wall.ready = true;
    }

    /// A pessoa quer passar a ver e responder daqui. O resto faz-se no Bindnet dos dois computadores.
    pub(super) fn link(&mut self, link: &Link) {
        link.send(UAC_LINK, &[]);
        self.ask.understood();
        (self.wall.say, self.wall.linkable) = (Say::Linking, false);
    }

    /// A pessoa carregou em «Abortar pedido».
    pub fn refuse(&mut self, link: &Link) {
        if !(self.wall.open && self.wall.refusable && self.wall.ready) {
            return;
        }
        link.send(UAC_REFUSE, &[]);
        (self.wall.say, self.wall.ready) = (Say::Refusing, false);
        self.start(WALL_READY_TIMER, ANSWER);
        self.show();
    }
}
