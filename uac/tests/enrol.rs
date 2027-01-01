//! Ligar por um caminho em que não se confia.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bindnet_uac::view::*;
use bindnet_uac::*;

fn key() -> PublicKey {
    Identity::generate().unwrap().0.public()
}

fn answer(helper: &PublicKey, commitment: &[u8]) -> Result<(Asked, [u8; REPLY_SIZE]), Refused> {
    Asked::answer(helper, commitment, &mut Tries::default(), SystemTime::now())
}

#[test]
fn both_get_the_same_code_and_each_others_key() {
    let (controller, helper) = (key(), key());
    let (enrol, commitment) = Enrol::start(&controller).unwrap();
    let (asked, reply) = answer(&helper, &commitment).unwrap();
    let (revealed, code, pinned) = enrol.reveal(&reply).unwrap();
    assert!(code.len() == 8 && code.bytes().all(|one| one.is_ascii_digit()));
    assert_eq!(pinned, helper);
    let typed = format!(" {} {}\r\n", &code[..4], &code[4..]);
    assert_eq!(asked.open(&revealed).unwrap().confirm(&typed), Some(controller));
}

#[test]
fn a_wrong_or_empty_code_authorizes_nobody() {
    for wrong in ["", "0", "123456789", "abcdefgh"] {
        let (enrol, commitment) = Enrol::start(&key()).unwrap();
        let (asked, reply) = answer(&key(), &commitment).unwrap();
        let (revealed, code, _) = enrol.reveal(&reply).unwrap();
        assert_ne!(wrong, code);
        assert_eq!(asked.open(&revealed).unwrap().confirm(wrong), None);
    }
}

/// Quem está no meio troca a chave num dos lados, no outro ou nos dois: os códigos deixam de coincidir.
#[test]
fn someone_in_the_middle_changes_the_code() {
    let (controller, helper, intruder) = (key(), key(), key());
    for (swap_controller, swap_helper) in [(true, false), (false, true), (true, true)] {
        let (enrol, commitment) = Enrol::start(&controller).unwrap();
        let (fake, forged) = Enrol::start(&intruder).unwrap();
        let (asked, mut reply) = answer(&helper, if swap_controller { &forged } else { &commitment }).unwrap();
        let (fake, _, _) = fake.reveal(&reply).unwrap();
        if swap_helper {
            // Só a chave: o número ao acaso do Windows fica igual.
            reply[..32].copy_from_slice(&intruder);
        }
        let (revealed, shown, _) = enrol.reveal(&reply).unwrap();
        let opened = asked.open(if swap_controller { &fake } else { &revealed }).unwrap();
        assert_eq!(opened.confirm(&shown), None, "{swap_controller} {swap_helper}");
    }
}

/// Começar e desistir também conta: senão, quem está no meio recomeçava até o código calhar.
#[test]
fn unfinished_tries_count_too() {
    let (_, commitment) = Enrol::start(&key()).unwrap();
    let (mut tries, now) = (Tries::default(), SystemTime::now());
    let mut start = |seconds| Asked::answer(&key(), &commitment, &mut tries, now + Duration::from_secs(seconds)).err();
    assert_eq!([start(0), start(1), start(2)], [None, None, None]);
    assert_eq!([start(3), start(61)], [Some(Refused::TooSoon); 2]);
    assert_eq!([start(62), start(63), start(64), start(65)], [None, None, None, Some(Refused::TooSoon)]);
}

/// Cada tentativa é um processo novo, que só sabe o que ficou guardado.
#[test]
fn a_new_process_does_not_start_counting_again() {
    let (_, commitment) = Enrol::start(&key()).unwrap();
    let mut stored: Option<Vec<u8>> = None;
    let mut process = |seconds: u64| {
        let now = UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds);
        let mut tries = Tries::load(stored.as_deref(), now);
        let refused = Asked::answer(&key(), &commitment, &mut tries, now).err();
        stored = Some(tries.bytes().to_vec());
        refused
    };
    assert_eq!([process(0), process(1), process(2)], [None; 3]);
    assert_eq!([process(3), process(61)], [Some(Refused::TooSoon); 2]);
    assert_eq!(process(62), None);
    assert_eq!([process(63), process(64)], [None; 2]);
    // O relógio recuou mil segundos: nem passa já, nem fica fechado até lá chegar.
    let back = 1_000_000 - 1_000;
    let mut tries = Tries::load(stored.as_deref(), UNIX_EPOCH);
    let mut at = |seconds: u64| {
        let now = UNIX_EPOCH + Duration::from_secs(back + seconds);
        let refused = Asked::answer(&key(), &commitment, &mut tries, now).err();
        tries = Tries::load(Some(&tries.bytes()), now);
        refused
    };
    assert_eq!([at(0), at(59), at(60)], [Some(Refused::TooSoon), Some(Refused::TooSoon), None]);
}

#[test]
fn a_damaged_count_is_a_spent_one() {
    let (_, commitment) = Enrol::start(&key()).unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
    for damaged in [&b""[..], b"123", &[0; TRIES_SIZE - 1], &[0; TRIES_SIZE + 1]] {
        let mut tries = Tries::load(Some(damaged), now);
        assert_eq!(Asked::answer(&key(), &commitment, &mut tries, now).err(), Some(Refused::TooSoon), "{damaged:?}");
        assert!(Asked::answer(&key(), &commitment, &mut tries, now + Duration::from_secs(60)).is_ok());
    }
}

#[test]
fn the_commitment_binds_every_byte() {
    for at in 0..REVEAL_SIZE {
        let (enrol, commitment) = Enrol::start(&key()).unwrap();
        let (asked, reply) = answer(&key(), &commitment).unwrap();
        let (mut revealed, _, _) = enrol.reveal(&reply).unwrap();
        revealed[at] ^= 1;
        assert_eq!(asked.open(&revealed).err(), Some(Refused::Signature), "byte {at}");
    }
}

#[test]
fn only_the_exact_sizes() {
    let (enrol, commitment) = Enrol::start(&key()).unwrap();
    assert_eq!(answer(&key(), &commitment[1..]).err(), Some(Refused::Malformed));
    let (asked, reply) = answer(&key(), &commitment).unwrap();
    assert_eq!(asked.open(&reply[1..]).err(), Some(Refused::Malformed));
    assert_eq!(enrol.reveal(&reply[..REPLY_SIZE - 1]).err(), Some(Refused::Malformed));
}
