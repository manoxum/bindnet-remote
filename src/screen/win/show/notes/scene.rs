//! O que a doca diz em cada caso: puro, sem janelas. O desenho é o da proposta C, a Doca.
use super::wall::Wall;

/// O tempo de uma ligação caída até a projeção acabar (ver `hub/resume.rs`): o anel cheio.
const WHOLE: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// Os comandos, por cima da imagem enquanto o rato lá estiver.
    Deck,
    /// Uma linha.
    Note,
    /// Uma folha que pede atenção.
    Sheet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ring {
    Spin,
    Part(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    End = 1,
    Refuse,
    Sound,
    How,
    Again,
}

impl Press {
    pub fn of(code: usize) -> Option<Press> {
        [Press::End, Press::Refuse, Press::Sound, Press::How, Press::Again].into_iter().find(|press| *press as usize == code)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Main,
    Plain,
    Danger,
    /// Um símbolo com o nome por baixo; `true`: ligado.
    Tool(&'static str, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: &'static str,
    pub press: Press,
    pub look: Look,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub size: Size,
    pub ring: Option<Ring>,
    pub tone: Tone,
    /// O orbe sem ondas: não há ligação.
    pub still: bool,
    /// Não está a chegar imagem: só então o orbe se mexe.
    pub alone: bool,
    pub badge: Option<&'static str>,
    pub clock: Option<u32>,
    pub title: String,
    pub note: String,
    pub buttons: Vec<Button>,
}

fn button(label: &'static str, press: Press, look: Look) -> Button {
    Button { label, press, look, ready: true }
}

fn scene(size: Size, title: &str, note: &str) -> Scene {
    Scene { size, ring: None, tone: Tone::Plain, still: false, alone: false, badge: None, clock: None, title: title.into(), note: note.into(), buttons: vec![] }
}

pub fn deck(name: &str, note: &str, sound: bool) -> Scene {
    let speaker = if sound { "\u{e767}" } else { "\u{e74f}" };
    let buttons = vec![
        button("Som", Press::Sound, Look::Tool(speaker, sound)),
        button("Como sair", Press::How, Look::Tool("\u{e946}", false)),
        button("Encerrar", Press::End, Look::Tool("\u{e8bb}", false)),
    ];
    Scene { buttons, ..scene(Size::Deck, name, note) }
}

pub fn countdown(left: u32) -> Scene {
    Scene {
        ring: Some(Ring::Part(f64::from(left.min(WHOLE)) / f64::from(WHOLE))),
        tone: Tone::Warn,
        still: true,
        clock: Some(left),
        buttons: vec![button("Encerrar agora", Press::End, Look::Plain)],
        ..scene(Size::Sheet, "A ligação caiu", "Volta sozinha. Se não voltar, este monitor fica livre.")
    }
}

/// O pedido de administrador ou o bloqueio: daqui só se pode recusar.
pub fn wall(wall: &Wall) -> Scene {
    let [title, note] = wall.words();
    let mut buttons = vec![];
    if wall.refusable {
        buttons.push(Button { ready: wall.ready, ..button("Abortar pedido", Press::Refuse, Look::Danger) });
    }
    buttons.push(button("Encerrar projeção", Press::End, Look::Plain));
    Scene { badge: Some("\u{ea18}"), buttons, ..scene(Size::Sheet, &title, &note) }
}

pub fn late() -> Scene {
    let buttons = vec![button("Tentar de novo", Press::Again, Look::Main), button("Encerrar", Press::End, Look::Plain)];
    Scene {
        alone: true,
        badge: Some("\u{e7b3}"),
        buttons,
        ..scene(Size::Sheet, "Ainda não há imagem", "O outro computador pode estar à espera de uma autorização.")
    }
}

pub fn stopped() -> Scene {
    Scene { ring: Some(Ring::Spin), alone: true, ..scene(Size::Note, "A imagem parou", "A tentar de novo…") }
}

pub fn back(name: &str) -> Scene {
    Scene { tone: Tone::Good, badge: Some("\u{e73e}"), ..scene(Size::Note, "Ligado outra vez", name) }
}

pub fn exit() -> Scene {
    scene(Size::Note, "Mantenha Esc para sair", "Durante 3 segundos")
}

/// O que o agente manda dizer: a primeira frase em cima, o resto por baixo.
pub fn told(text: &str) -> Scene {
    let (title, note) = text.split_once(". ").unwrap_or((text.trim_end_matches('.'), ""));
    Scene { badge: Some("\u{e946}"), ..scene(Size::Note, title, note) }
}

pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
