use super::*;
const BUTTON: u8 = 13;
const KEY: u8 = 15;

#[tokio::test(start_paused = true)]
async fn the_next_packet_brings_what_was_lost_and_nothing_arrives_twice() {
    let (mut here, mut there) = (Gestures::default(), Gestures::default());
    here.push(KEY, vec![0, 30, 1]);
    drop(here.compose(AGAIN).unwrap());
    here.push(BUTTON, vec![1, 16, 1]);
    let packet = here.compose(AGAIN).unwrap();
    assert_eq!(there.read(&packet).unwrap(), [(KEY, vec![0, 30, 1]), (BUTTON, vec![1, 16, 1])]);
    assert_eq!(there.read(&packet).unwrap(), []);
    // Sem nada atrás, repete-se sozinho até haver confirmação.
    assert!(here.compose(AGAIN).is_none());
    tokio::time::advance(AGAIN).await;
    assert_eq!(here.compose(AGAIN).unwrap().len(), packet.len());
    assert_eq!(here.read(&there.compose(AGAIN).unwrap()).unwrap(), []);
    assert!(here.again().is_none() && here.pending.is_empty() && here.bytes == 0);
    assert!(here.compose(AGAIN).is_none() && there.compose(AGAIN).is_none(), "a conversa acaba");
}

#[tokio::test(start_paused = true)]
async fn close_by_a_lost_one_goes_again_sooner() {
    let mut here = Gestures::default();
    here.push(KEY, vec![0, 30, 1]);
    drop(here.compose(Duration::from_micros(800)).unwrap());
    tokio::time::advance(SOONEST).await;
    assert!(here.compose(Duration::from_micros(800)).is_some());
}

#[test]
fn broken_packets_change_nothing() {
    let (mut here, mut there) = (Gestures::default(), Gestures::default());
    here.push(KEY, vec![0, 30, 1]);
    let good = here.compose(AGAIN).unwrap();
    for cut in 0..good.len() {
        assert!(cut == 16 || there.read(&good[..cut]).is_none(), "{cut}");
    }
    for (at, value) in [(0, 1), (8, 1), (15, 1), (16, 255), (17, 4)] {
        let mut bad = good.clone();
        bad[at] = value;
        assert!(there.read(&bad).is_none(), "{at}");
    }
    assert_eq!(there.read(&good).unwrap().len(), 1);
}
