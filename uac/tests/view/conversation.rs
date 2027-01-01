//! A conversa cifrada, depois da apresentação.
use std::collections::VecDeque;

use super::*;

#[test]
fn both_ways_and_nothing_in_the_clear() {
    let mut case = case();
    let now = case.now;
    assert_eq!(case.offer.message().len(), HELLO_SIZE);
    let (mut helper, mut viewer) = case.joined();
    for content in [b"Windows Command Processor".to_vec(), vec![], vec![7; MAX_PIECE]] {
        let image = helper.seal(&content, now).unwrap();
        assert!([1024, 4096, 16384, 2 + MAX_PIECE].contains(&(image.len() - 33)), "o tamanho diz o que lá vai");
        assert!(content.is_empty() || !image.windows(8).any(|part| part == &content[..8]));
        assert_eq!(viewer.open(&image, now), Ok(content));
    }
    let sizes: Vec<_> = [&b""[..], b"clique", &[7; MAX_REPLY]]
        .into_iter()
        .map(|content| {
            let click = viewer.seal(content, now).unwrap();
            assert_eq!(helper.open(&click, now).as_deref(), Ok(content));
            click.len()
        })
        .collect();
    assert!(sizes.iter().all(|size| *size == sizes[0]), "o tamanho diz o que lá vai: {sizes:?}");
    assert_eq!(refusal(helper.seal(&[0; MAX_PIECE + 1], now)), Refused::Malformed);
    assert_eq!(refusal(viewer.seal(&[0; MAX_REPLY + 1], now)), Refused::Malformed);
}

#[test]
fn a_piece_missing_repeated_or_changed_ends_it() {
    let refused = |pick: fn(Vec<Vec<u8>>) -> Vec<u8>, first: bool| {
        let mut case = case();
        let now = case.now;
        let (mut helper, mut viewer) = case.joined();
        let pieces: Vec<_> = (0..3u8).map(|one| helper.seal(&[one; 40], now).unwrap()).collect();
        if first {
            viewer.open(&pieces[0], now).unwrap();
        }
        let why = refusal(viewer.open(&pick(pieces.clone()), now));
        assert_eq!(refusal(viewer.open(&pieces[usize::from(first)], now)), Refused::Closed, "não recomeça");
        assert_eq!(refusal(viewer.seal(b"clique", now)), Refused::Closed);
        why
    };
    assert_eq!(refused(|pieces| pieces[2].clone(), true), Refused::Gap);
    assert_eq!(refused(|pieces| pieces[0].clone(), true), Refused::Repeated);
    assert_eq!(refused(|pieces| [&pieces[0][..30], &[pieces[0][30] ^ 1], &pieces[0][31..]].concat(), false), Refused::Signature);
    // O número da última recebida também vai assinado.
    assert_eq!(refused(|pieces| [&pieces[0][..16], &[1], &pieces[0][17..]].concat(), false), Refused::Signature);
    assert_eq!(refused(|pieces| [&pieces[0][..17], &pieces[1][17..]].concat(), false), Refused::Signature);
    assert_eq!(refused(|_| vec![7; 12], false), Refused::Malformed);
}

/// Os mesmos dois computadores e o mesmo UAC: cada conversa tem chaves suas.
#[test]
fn nothing_comes_back_to_who_sent_it_nor_from_another_session() {
    let mut case = case();
    let now = case.now;
    let (mut helper, mut viewer) = case.joined();
    let (image, click) = (helper.seal(&[7; 1 + MAX_REPLY], now).unwrap(), viewer.seal(b"clique", now).unwrap());
    // Os tamanhos de cada sentido já não se confundem.
    assert_eq!(refusal(helper.open(&image, now)), Refused::Malformed);
    assert_eq!(refusal(viewer.open(&click, now)), Refused::Malformed);
    case.offer.again(&case.helper).unwrap();
    let (mut helper, mut viewer) = case.joined();
    assert_eq!(refusal(helper.open(&click, now)), Refused::Signature);
    assert_eq!(refusal(viewer.open(&image, now)), Refused::Signature);
}

#[test]
fn silence_and_the_end_of_the_prompt_end_it() {
    let mut case = case();
    let (mut helper, mut viewer) = case.joined();
    let mut now = case.now;
    for side in [&helper, &viewer] {
        assert_eq!(side.alive(now + VIEW_SILENCE), Err(Refused::Expired));
    }
    while now + Duration::from_secs(1) < case.now + Mode::Prompt.life() {
        now += Duration::from_secs(1);
        let (image, click) = (helper.seal(b"", now).unwrap(), viewer.seal(b"", now).unwrap());
        viewer.open(&image, now).unwrap();
        helper.open(&click, now).unwrap();
    }
    assert_eq!(refusal(helper.seal(b"", case.now + Mode::Prompt.life())), Refused::Expired);
    assert_eq!(refusal(helper.seal(b"", now)), Refused::Closed, "não recomeça");
}

/// O agente guarda tudo e entrega uma mensagem de vez em quando: são autênticas e por ordem, mas velhas.
#[test]
fn old_messages_let_out_slowly_do_not_keep_it_alive() {
    let mut case = case();
    let (mut helper, mut viewer) = case.joined();
    let at = |tenths: u64| case.now + Duration::from_millis(tenths * 100);
    let held: Vec<_> = (0..20).map(|one| helper.seal(b"imagem", at(one)).unwrap()).collect();
    for (one, piece) in held.iter().take(3).enumerate() {
        let now = at(one as u64 * 9);
        viewer.seal(b"", now).unwrap();
        viewer.open(piece, now).unwrap();
        assert_eq!(viewer.lag(now), None, "nada prova que seja de agora");
    }
    assert_eq!(refusal(viewer.open(&held[3], at(30))), Refused::Expired);
}

/// Um clique guardado chega autêntico, mas diz-se há quanto tempo pode ter sido dado.
#[test]
fn a_held_click_shows_its_age() {
    let mut case = case();
    let (mut helper, mut viewer) = case.joined();
    let at = |ms: u64| case.now + Duration::from_millis(ms);
    let image = helper.seal(b"imagem", at(100)).unwrap();
    viewer.open(&image, at(120)).unwrap();
    let click = viewer.seal(b"clique", at(130)).unwrap();
    helper.seal(b"imagem", at(1000)).unwrap();
    helper.open(&click, at(2000)).unwrap();
    assert_eq!(helper.lag(at(2000)), Some(Duration::from_millis(1900)));
}

/// Quatro sinais por segundo e 200 ms de caminho para cada lado: a conversa aguenta, e a idade fica abaixo de 1 s.
#[test]
fn a_slow_but_honest_network_keeps_it_alive() {
    let mut case = case();
    let (mut helper, mut viewer) = case.joined();
    let mut images: VecDeque<(Instant, Vec<u8>)> = VecDeque::new();
    let mut signals = images.clone();
    for step in 0..2000u64 {
        let now = case.now + Duration::from_millis(step * 50);
        while let Some((_, image)) = images.pop_front_if(|(due, _)| *due <= now) {
            viewer.open(&image, now).unwrap();
        }
        while let Some((_, signal)) = signals.pop_front_if(|(due, _)| *due <= now) {
            helper.open(&signal, now).unwrap();
            assert!(step < 20 || helper.lag(now).unwrap() < Duration::from_secs(1));
        }
        if step % 5 == 0 {
            images.push_back((now + Duration::from_millis(200), helper.seal(b"", now).unwrap()));
        }
        if step % 5 == 3 {
            signals.push_back((now + Duration::from_millis(200), viewer.seal(b"", now).unwrap()));
        }
    }
}
