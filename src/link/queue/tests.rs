use super::*;
use crate::wire::frames::{BUTTON, CHUNK, KEY, TEXT, VIEW_INFO};

#[tokio::test]
async fn control_first_and_motions_merge() {
    let queue = Queue::default();
    queue.bulk(CHUNK, vec![1]);
    assert!(queue.media(VIDEO, vec![0; 100], 50));
    assert!(!queue.media(VIDEO, vec![0; 100], 50));
    assert!(queue.media(AUDIO, vec![0; 100], 50));
    queue.control(MOTION, frames::motion(1.0, 2.0));
    queue.control(MOTION, frames::motion(3.0, 4.0));
    queue.control(BUTTON, frames::code(272, true));
    queue.control(MOTION, frames::motion(5.0, 6.0));
    assert_eq!(queue.next().await, (MOTION, frames::motion(4.0, 6.0)));
    let mut order = vec![];
    for _ in 0..5 {
        order.push(queue.next().await.0);
    }
    // O clique fica entre os dois movimentos.
    assert_eq!(order, [BUTTON, MOTION, AUDIO, VIDEO, CHUNK]);
}

#[tokio::test]
async fn a_newer_whole_picture_replaces_what_waits() {
    let queue = Queue::default();
    for (key, number) in [(true, 1), (false, 2), (true, 3), (false, 4)] {
        assert!(queue.media(VIDEO, frames::video(key, number, &[0]), 1 << 20));
    }
    queue.superseded().await;
    assert_eq!(queue.heavy().await.1, frames::video(true, 3, &[0]));
    assert_eq!(queue.heavy().await.1, frames::video(false, 4, &[0]));
    // Já não há nada: o espaço contou o que se deitou fora.
    queue.room().await;
}

/// Entre dois pedaços só passa o que é pequeno, por ordem, e nunca o anúncio de uma imagem nova.
#[test]
fn only_small_frames_go_between_pieces() {
    let queue = Queue::default();
    queue.control(BUTTON, frames::code(272, true));
    queue.control(TEXT, vec![b'a'; 5000]);
    queue.control(BUTTON, frames::code(272, false));
    assert_eq!(queue.between(4096, false).map(|frame| frame.0), Some(BUTTON));
    assert!(queue.between(4096, false).is_none(), "o texto grande segura o que vem atrás");
    queue.media(AUDIO, vec![0; 100], 50);
    assert_eq!(queue.between(4096, false).map(|frame| frame.0), Some(AUDIO));
    let queue = Queue::default();
    queue.control(VIEW_INFO, vec![]);
    assert!(queue.between(4096, false).is_none());
}

/// Um texto copiado a caminho deixa passar o rato e as letras, mas não o que o cola.
#[test]
fn a_copied_text_only_holds_what_could_paste_it() {
    let queue = Queue::default();
    for (code, down) in [(30, true), (30, false), (29, true), (47, true)] {
        queue.control(MOTION, frames::motion(1.0, 0.0));
        queue.control(KEY, frames::code(code, down));
    }
    let passed = std::iter::from_fn(|| queue.between(4096, true)).collect::<Vec<_>>();
    assert_eq!(passed.len(), 7);
    assert_eq!(passed.iter().filter(|(kind, _)| *kind == KEY).next_back().unwrap().1, frames::code(29, true));
    assert_eq!(queue.between(4096, false).map(|frame| frame.1), Some(frames::code(47, true)), "acabado o texto, cola");
    queue.control(BUTTON, frames::code(272, true));
    assert!(queue.between(4096, true).is_none(), "um clique pode ser no menu Colar");
}
