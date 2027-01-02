//! A conversa do lado do ajudante, com um ecrã seguro a fingir.
use super::answer::{ONE, look, paint, watch};
use super::picture::prompt;
use super::*;

/// O que o ajudante veria, e o que carregou.
pub struct Screen {
    pub now: Result<Option<Look>, Refused>,
    /// O Windows mudou mesmo antes de carregar.
    moved: bool,
    pub acts: Vec<String>,
    pub looks: u32,
    pub local: bool,
}

impl Stage for Screen {
    fn look(&mut self) -> Result<Option<Look>, Refused> {
        self.looks += 1;
        self.now.clone()
    }

    fn local(&mut self) -> bool {
        self.local
    }

    fn act(&mut self, prompt: Prompt, act: &Act) -> bool {
        assert_eq!(prompt, ONE);
        if !self.moved {
            self.acts.push(format!("{act:?}"));
        }
        !self.moved
    }
}

pub struct Both {
    pub talk: Talk,
    pub viewer: Channel,
    pub board: Board,
    pub screen: Screen,
    pub now: Instant,
}

impl Both {
    pub fn new(first: Option<Look>) -> Self {
        let mut case = case();
        let (helper, viewer) = case.joined();
        let screen = Screen { now: Ok(first), moved: false, acts: vec![], looks: 0, local: false };
        Self { talk: Talk::new(helper), viewer, board: Board::default(), screen, now: case.now }
    }

    /// Passa o tempo, entrega tudo o que o ajudante manda e diz o que quem vê ficou a saber.
    pub fn after(&mut self, millis: u64) -> Result<Vec<Seen>, Refused> {
        self.now += Duration::from_millis(millis);
        let mut seen = vec![];
        while let Some(message) = self.talk.next(self.now, &mut self.screen)? {
            seen.push(self.board.take(&self.viewer.open(&message, self.now).unwrap()).unwrap());
        }
        seen.retain(|one| *one != Seen::Nothing);
        Ok(seen)
    }

    pub fn say(&mut self, reply: Reply) -> Result<bool, Refused> {
        let message = self.viewer.seal(&reply.write(), self.now).unwrap();
        self.talk.hear(&message, self.now, &mut self.screen)
    }

    pub fn armed(picture: &Picture) -> Self {
        let mut both = Self::new(Some(look(picture)));
        assert_eq!(both.after(0), Ok(vec![Seen::Picture(1)]));
        assert_eq!(both.say(Reply::Shown(1)), Ok(true));
        assert_eq!(both.say(Reply::Arm(1)), Ok(true));
        for _ in 0..9 {
            both.after(100).unwrap();
        }
        both
    }
}

#[test]
fn a_click_reaches_the_prompt_once() {
    let mut both = Both::armed(&prompt(456, 376, 1));
    assert_eq!(both.say(Reply::Click(1, 40, 300)), Ok(true));
    assert_eq!(both.say(Reply::Click(1, 40, 300)), Ok(true));
    assert_eq!(both.after(0), Ok(vec![Seen::Refused]), "o segundo veio cedo demais");
    assert_eq!(both.screen.acts, ["Click(40, 300)"]);
    let count = both.talk.count();
    assert_eq!((count.done, count.refused, count.streak), (1, 1, 1));
}

/// Conferido outra vez mesmo antes de carregar: se mudou aí, conta como recusa.
#[test]
fn what_changes_at_the_last_moment_is_refused() {
    let mut both = Both::armed(&prompt(456, 376, 1));
    both.screen.moved = true;
    for _ in 0..3 {
        assert_eq!(both.say(Reply::Click(1, 40, 300)), Ok(true));
        assert_eq!(both.after(400), Ok(vec![Seen::Refused]));
    }
    assert!(both.screen.acts.is_empty());
    assert_eq!(both.talk.count().streak, 3);
}

/// Ctrl+Alt+Del, bloqueio ou outra dúvida: nem imagem nem clique, e a conversa espera.
#[test]
fn in_doubt_it_waits_without_picture_or_click() {
    let first = prompt(456, 376, 1);
    let mut both = Both::armed(&first);
    both.screen.now = Ok(None);
    assert_eq!(both.say(Reply::Click(1, 40, 300)), Ok(true));
    assert_eq!(both.after(0), Ok(vec![Seen::Refused]));
    assert_eq!(both.after(500), Ok(vec![]));
    assert!(both.screen.acts.is_empty());
    both.screen.now = Ok(Some(look(&paint(&first, (400, 30)))));
    assert_eq!(both.after(500), Ok(vec![Seen::Picture(2)]));
}

#[test]
fn before_the_first_picture_only_a_signal_is_taken() {
    let mut both = Both::new(None);
    assert_eq!(both.after(0), Ok(vec![]));
    assert_eq!(both.say(Reply::Press(1, Key::Enter)), Err(Refused::Malformed));
    assert!(both.screen.acts.is_empty());
}

/// O Windows passou a poder pedir senha, ou o pedido é outro: a conversa acaba sem mais imagem nenhuma.
#[test]
fn another_prompt_or_a_password_ends_it() {
    let picture = prompt(456, 376, 1);
    for next in [Prompt { born: 8, ..ONE }, Prompt { window: 51, ..ONE }, Prompt { process: 9, ..ONE }] {
        let mut both = Both::armed(&picture);
        both.screen.now = Ok(Look::taken(&watch(next), picture.clone(), &watch(next)));
        assert_eq!(both.after(500), Err(Refused::Session));
    }
    let mut both = Both::armed(&picture);
    both.screen.now = Err(Refused::Mode);
    assert_eq!(both.say(Reply::Click(1, 40, 300)), Ok(true));
    assert!(both.screen.acts.is_empty());
    assert_eq!(both.after(500), Err(Refused::Mode));
}
