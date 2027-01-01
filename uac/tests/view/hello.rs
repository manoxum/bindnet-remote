//! A oferta do ajudante e a resposta de quem vê.
use super::*;

#[test]
fn any_changed_byte_of_either_hello_is_refused() {
    let mut case = case();
    let offer = case.offer.message().to_vec();
    let (answer, _) = case.view(&offer).unwrap();
    for at in 0..HELLO_SIZE {
        let (mut first, mut second) = (offer.clone(), answer.clone());
        first[at] ^= 1;
        second[at] ^= 1;
        assert!(case.view(&first).is_err(), "oferta, byte {at}");
        let mut fresh = Offer::new(&case.helper, &case.challenge, vec![case.controller.public()], case.now).unwrap();
        assert!(fresh.accept(&second, case.now).is_err(), "resposta, byte {at}");
    }
    assert!(case.view(&offer[1..]).is_err() && case.view(&answer).is_err() && case.offer.accept(&offer, case.now).is_err());
    assert!(case.offer.accept(&answer, case.now).is_ok());
}

#[test]
fn only_the_pinned_helper_and_who_may_see() {
    let mut case = case();
    let fake = Offer::new(&key(), &case.challenge, vec![], case.now).unwrap();
    assert_eq!(refusal(case.view(fake.message())), Refused::Identity);
    let stranger = key();
    let (answer, _) = view(&stranger, &case.helper.public(), &case.challenge, case.offer.message(), case.now).unwrap();
    assert_eq!(refusal(case.offer.accept(&answer, case.now)), Refused::Signature);
    case.joined();
}

/// Duas ofertas do mesmo UAC, com a mesma sessão: a resposta a uma não serve na outra, nem a outro pedido.
#[test]
fn an_answer_is_for_one_offer_only() {
    let mut first = case();
    let (answer, _) = first.view(first.offer.message()).unwrap();
    let mut again = Offer::new(&first.helper, &first.challenge, vec![first.controller.public()], first.now).unwrap();
    assert_eq!(refusal(again.accept(&answer, first.now)), Refused::Signature);
    let (_, other) = Helper::start(Mode::Prompt, vec![], first.now).unwrap();
    let mut next = Offer::new(&first.helper, &other, vec![first.controller.public()], first.now).unwrap();
    assert_eq!(refusal(next.accept(&answer, first.now)), Refused::Session);
    assert_eq!(refusal(first.view(next.message())), Refused::Session);
    first.offer.accept(&answer, first.now).unwrap();
    assert_eq!(refusal(first.offer.accept(&answer, first.now)), Refused::Busy);
}

#[test]
fn only_a_prompt_is_seen() {
    let now = Instant::now();
    for mode in [Mode::Window, Mode::Lock] {
        let (_, challenge) = Helper::start(mode, vec![], now).unwrap();
        assert_eq!(refusal(Offer::new(&key(), &challenge, vec![], now)), Refused::Mode);
    }
}

#[test]
fn late_answers_and_a_flood_are_refused() {
    let mut case = case();
    let (answer, _) = case.view(case.offer.message()).unwrap();
    assert_eq!(refusal(case.offer.accept(&answer, case.now + Mode::Prompt.life())), Refused::Expired);
    for _ in 0..16 {
        assert_eq!(refusal(case.offer.accept(b"lixo", case.now)), Refused::Malformed);
    }
    assert_eq!(refusal(case.offer.accept(&answer, case.now)), Refused::Closed);
    // Oferecer outra vez não apaga o que já se contou, nem dá mais tempo.
    case.offer.again(&case.helper).unwrap();
    let (answer, _) = case.view(case.offer.message()).unwrap();
    assert_eq!(refusal(case.offer.accept(&answer, case.now)), Refused::Closed);
}
