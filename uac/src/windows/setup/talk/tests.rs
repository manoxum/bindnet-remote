//! O canal a sério, com o agente e o outro computador a fingir. Nada se grava no registo.
use std::io::{Read, Write};
use std::sync::mpsc::channel;

use bindnet_uac::Identity;
use bindnet_uac::view::{Enrol, REPLY_SIZE};

use super::*;
use crate::windows::pipe::tests::{agent, line};
use crate::windows::system::event;

struct Memory {
    own: PublicKey,
    tries: Tries,
    kept: usize,
    admitted: Vec<PublicKey>,
}

impl Vault for Memory {
    fn identity(&mut self) -> Result<PublicKey> {
        Ok(self.own)
    }
    fn tries(&mut self) -> Result<Tries> {
        Ok(self.tries.clone())
    }
    fn keep(&mut self, tries: &Tries) -> Result {
        (self.tries, self.kept) = (tries.clone(), self.kept + 1);
        Ok(())
    }
    fn admit(&mut self, key: PublicKey) -> Result {
        self.admitted.push(key);
        Ok(())
    }
}

fn key() -> PublicKey {
    Identity::generate().unwrap().0.public()
}

fn memory() -> Memory {
    Memory { own: key(), tries: Tries::default(), kept: 0, admitted: vec![] }
}

/// Um computador que pede, e o que a pessoa escreve ao ler o código; devolve o que ele ouviu no fim.
fn run(
    name: &str,
    memory: &mut Memory,
    viewer: PublicKey,
    types: impl FnOnce(String) -> Option<String> + Send + 'static,
) -> (Result<Option<PublicKey>>, Vec<u8>) {
    let (stop, (mut line, name)) = (event().unwrap(), line(&format!("ligar-{name}"), 64));
    let (send, typed) = channel();
    let other = std::thread::spawn(move || {
        let (mut pipe, mut heard) = (agent(&name), vec![]);
        let (enrol, commitment) = Enrol::start(&viewer).unwrap();
        pipe.write_all(&commitment).unwrap();
        let mut reply = [0; REPLY_SIZE];
        if pipe.read_exact(&mut reply).is_err() {
            return heard;
        }
        let (revealed, code, _) = enrol.reveal(&reply).unwrap();
        pipe.write_all(&revealed).unwrap();
        match types(code) {
            Some(code) => send.send(code).unwrap(),
            // A janela continua aberta: quem sai é o outro computador.
            None => {
                std::mem::forget(send);
                return heard;
            }
        }
        let _ = pipe.read_to_end(&mut heard);
        heard
    });
    let done = talk(&mut line, memory, stop.0, || (), &typed);
    drop(line);
    (done, other.join().unwrap())
}

#[test]
fn the_right_code_admits_that_computer_and_only_it() {
    let (mut memory, viewer) = (memory(), key());
    let (done, heard) = run("certo", &mut memory, viewer, Some);
    assert_eq!((done, heard), (Ok(Some(viewer)), vec![DONE]));
    assert_eq!((memory.admitted, memory.kept), (vec![viewer], 1));
}

#[test]
fn a_wrong_code_admits_nobody_and_the_fourth_try_waits() {
    let mut memory = memory();
    for at in 0..3 {
        let (done, heard) = run(&format!("errado-{at}"), &mut memory, key(), |code| Some(if code == "00000000" { "1".into() } else { "00000000".into() }));
        assert!(done.unwrap_err().contains("não é o que está"));
        assert_eq!(heard, [WRONG]);
    }
    let (done, _) = run("quarto", &mut memory, key(), Some);
    assert!(done.unwrap_err().contains("um minuto"));
    assert!(memory.admitted.is_empty() && memory.kept == 4);
}

/// A tentativa já contou quando o outro sai sem dizer nada.
#[test]
fn leaving_halfway_counts_and_admits_nobody() {
    let mut memory = memory();
    let (done, _) = run("sai", &mut memory, key(), |_| None);
    assert_eq!(done, Err(LEFT.into()));
    assert!(memory.admitted.is_empty() && memory.kept == 1);
}

#[test]
fn closing_the_window_ends_it_without_a_word() {
    let (stop, (mut line, _)) = (event().unwrap(), line("ligar-fecha", 64));
    stop.signal();
    let (mut memory, (_send, typed)) = (memory(), channel());
    assert_eq!(talk(&mut line, &mut memory, stop.0, || panic!("não há código"), &typed), Ok(None));
    assert_eq!(memory.kept, 0);
}
