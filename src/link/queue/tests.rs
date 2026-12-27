use super::*;
use crate::wire::frames::{BUTTON, CHUNK};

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
