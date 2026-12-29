use std::net::UdpSocket;

use super::*;

#[test]
fn the_signed_knock_is_the_one_the_computer_checks() {
    // O mesmo que punch.PhoneTag do backend, com a mesma chave e o mesmo número.
    let key = [7; 32];
    let mine: [u8; 16] = std::array::from_fn(|at| at as u8);
    assert_eq!(knock::tag(&key, &mine)[..4], [0xab, 0xf1, 0x32, 0x9f]);
    let signed = knock::packet(&key).unwrap();
    assert_eq!((signed.len(), signed[9]), (42, 3));
    assert_eq!(knock::tag(&key, signed[10..26].try_into().unwrap()), signed[26..]);
    let unsigned = knock::packet(&[]).unwrap();
    assert_eq!((unsigned.len(), unsigned[9], &unsigned[26..]), (42, 0, &[0; 16][..]));
}

#[tokio::test]
async fn a_silent_computer_gets_knocks_and_no_door_opens() {
    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    silent.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let target = Target { address: silent.local_addr().unwrap(), stun: String::new(), key: vec![1; 32], hello: "{}".into(), port: 0 };
    let (state, watching) = watch::channel(State::default());
    let work = tokio::spawn(run(target, Box::new(|_| true), Arc::new(state)));
    let got = tokio::task::spawn_blocking(move || {
        let mut packet = [0; 100];
        silent.recv_from(&mut packet).map(|(size, _)| (size, packet[9]))
    });
    assert_eq!(got.await.unwrap().unwrap(), (42, 3));
    assert!(watching.borrow().door.is_none() && watching.borrow().local != 0);
    work.abort();
}
