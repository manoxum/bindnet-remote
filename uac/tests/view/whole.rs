//! Do ecrã seguro ao clique, pela conversa cifrada.
use super::answer::{ONE, look};
use super::picture::prompt;
use super::*;

#[test]
fn from_the_secure_screen_to_the_click_and_back() {
    let mut case = case();
    let (mut helper, mut viewer) = case.joined();
    let (mut desk, mut board) = (Desk::new(ONE), Board::default());
    let picture = prompt(456, 376, 1);
    let mut now = case.now;
    for piece in desk.show(look(&picture)).unwrap() {
        let sealed = helper.seal(&piece, now).unwrap();
        board.take(&viewer.open(&sealed, now).unwrap()).unwrap();
    }
    let mut say = |reply: Reply, now: Instant| {
        let signal = helper.seal(&[], now).unwrap();
        viewer.open(&signal, now).unwrap();
        let sealed = viewer.seal(&reply.write(), now).unwrap();
        let content = helper.open(&sealed, now).unwrap();
        desk.hear(&content, now, helper.lag(now), || Some(look(&picture)))
    };
    assert_eq!(say(Reply::Shown(1), now), Ok(Act::Nothing));
    assert_eq!(say(Reply::Arm(1), now), Ok(Act::Nothing));
    now += Duration::from_millis(900);
    assert_eq!(say(Reply::Click(1, 40, 300), now), Ok(Act::Click(40, 300)));
}
