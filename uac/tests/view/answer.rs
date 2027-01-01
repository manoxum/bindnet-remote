//! Quando um clique conta. O que se protege: ninguém aprova um pedido que não viu, nem sem querer.
use super::picture::{give, prompt};
use super::*;

const SOON: Option<Duration> = Some(Duration::from_millis(100));

pub const ONE: Prompt = Prompt { process: 22336, born: 7, window: 50 };

/// O ecrã seguro com este pedido à frente.
pub fn watch(prompt: Prompt) -> Watch {
    Watch { desktop: Desktop { secure: true, consent: true, unlocked: true, ..Desktop::default() }, focus: Some(prompt), covers: false }
}

pub fn look(picture: &Picture) -> Look {
    Look::taken(&watch(ONE), picture.clone(), &watch(ONE)).unwrap()
}

struct Seat {
    desk: Desk,
    board: Board,
    now: Instant,
    number: u32,
}

impl Seat {
    fn new() -> Self {
        Self { desk: Desk::new(ONE), board: Board::default(), now: Instant::now(), number: 0 }
    }

    fn after(&mut self, ms: u64) -> &mut Self {
        self.now += Duration::from_millis(ms);
        self
    }

    /// O ajudante manda e quem vê mostra.
    fn show(&mut self, picture: &Picture) -> &mut Self {
        let pieces = self.desk.show(look(picture)).expect("havia que mostrar");
        let Ok(Seen::Picture(number)) = give(&mut self.board, &pieces) else { panic!("não chegou") };
        assert_eq!(self.board.picture(), Some(picture));
        self.number = number;
        assert_eq!(self.say(Reply::Shown(number), picture), Ok(Act::Nothing));
        self
    }

    fn arm(&mut self, picture: &Picture) -> &mut Self {
        assert_eq!(self.say(Reply::Arm(self.number), picture), Ok(Act::Nothing));
        self
    }

    /// `current` é o que está agora no ecrã seguro.
    fn say(&mut self, reply: Reply, current: &Picture) -> Result<Act, Refused> {
        self.desk.hear(&reply.write(), self.now, SOON, || Some(look(current)))
    }

    fn click(&mut self, current: &Picture) -> Result<Act, Refused> {
        self.say(Reply::Click(self.number, 40, 300), current)
    }
}

#[test]
fn a_click_counts_for_what_was_seen() {
    let picture = prompt(456, 376, 1);
    let mut seat = Seat::new();
    seat.show(&picture).after(900).arm(&picture).after(800);
    assert_eq!(seat.click(&picture), Ok(Act::Click(40, 300)));
    for key in [Key::Enter, Key::Escape, Key::Tab] {
        seat.after(300);
        assert_eq!(seat.say(Reply::Press(1, key), &picture), Ok(Act::Press(key)));
    }
    assert_eq!(seat.say(Reply::Leave, &picture), Ok(Act::Leave));
}

/// O pedido trocou-se por outro entre a imagem e o clique: «Sim» está no mesmo sítio, mas o nome é outro.
#[test]
fn another_name_behind_the_same_button_is_refused() {
    let (seen, real) = (prompt(456, 376, 1), prompt(456, 376, 2));
    let mut seat = Seat::new();
    seat.show(&seen).arm(&seen).after(900);
    assert_eq!(seat.click(&real), Ok(Act::Refuse));
    // Vista a nova, já conta; e a antiga deixa de servir.
    seat.show(&real).after(400);
    assert_eq!(seat.click(&real), Ok(Act::Click(40, 300)));
    assert_eq!(seat.say(Reply::Click(1, 40, 300), &real), Err(Refused::Malformed));
}

#[test]
fn without_answering_first_nothing_counts() {
    let picture = prompt(456, 376, 1);
    let mut seat = Seat::new();
    seat.show(&picture).after(5000);
    assert_eq!(seat.click(&picture), Ok(Act::Refuse), "desarmada");
    seat.arm(&picture).after(799);
    assert_eq!(seat.click(&picture), Ok(Act::Refuse), "cedo demais");
    // Armar outra vez não recomeça a conta nem a encurta.
    seat.arm(&picture).after(1);
    assert_eq!(seat.click(&picture), Ok(Act::Click(40, 300)));
    seat.after(299);
    assert_eq!(seat.click(&picture), Ok(Act::Refuse), "duplo clique");
}

#[test]
fn an_old_click_or_a_failed_look_is_refused() {
    let picture = prompt(456, 376, 1);
    let mut seat = Seat::new();
    seat.show(&picture).arm(&picture).after(900);
    let click = Reply::Click(1, 1, 1).write();
    for lag in [None, Some(Duration::from_millis(1501))] {
        assert_eq!(seat.desk.hear(&click, seat.now, lag, || Some(look(&picture))), Ok(Act::Refuse));
    }
    assert_eq!(seat.desk.hear(&click, seat.now, SOON, || None), Ok(Act::Refuse), "a janela em foco já não é o pedido");
}

#[test]
fn a_reply_that_cannot_be_ends_it() {
    let picture = prompt(456, 376, 1);
    let first = |reply: Reply| Seat::new().say(reply, &picture);
    assert_eq!(first(Reply::Arm(0)), Err(Refused::Malformed), "sem imagem");
    assert_eq!(first(Reply::Click(0, 1, 1)), Err(Refused::Malformed));
    assert_eq!(first(Reply::Shown(1)), Err(Refused::Malformed));
    let mut seat = Seat::new();
    seat.show(&picture).arm(&picture).after(900);
    assert_eq!(seat.say(Reply::Click(1, 456, 1), &picture), Err(Refused::Malformed), "fora do pedido");
    for bad in [&[9][..], &[3, 0, 0, 0, 1], &[4, 0, 0, 0, 1, 3], &[5, 0], &[1, 0, 0]] {
        assert_eq!(seat.desk.hear(bad, seat.now, SOON, || None), Err(Refused::Malformed), "{bad:?}");
    }
    assert_eq!(seat.desk.hear(&[], seat.now, None, || None), Ok(Act::Nothing), "um sinal");
}

/// Parado não gasta nada; com um botão realçado seguem só os quadrados dele, e uma de cada vez.
#[test]
fn only_what_changed_is_sent() {
    let first = prompt(456, 376, 1);
    let mut bgra: Vec<u8> = first.pixels().iter().flat_map(|[b, g, r]| [*b, *g, *r, 0]).collect();
    bgra[(300 * 456 + 40) * 4] = 200;
    let hovered = Picture::captured(456, 376, &bgra).unwrap();
    let mut seat = Seat::new();
    seat.show(&first);
    assert!(seat.desk.show(look(&first)).is_none());
    let pieces = seat.desk.show(look(&hovered)).unwrap();
    assert!(pieces.iter().map(Vec::len).sum::<usize>() < 200);
    assert!(seat.desk.show(look(&first)).is_none(), "a anterior ainda não foi vista");
    assert_eq!(give(&mut seat.board, &pieces), Ok(Seen::Picture(2)));
    assert_eq!(seat.board.picture(), Some(&hovered));
}
