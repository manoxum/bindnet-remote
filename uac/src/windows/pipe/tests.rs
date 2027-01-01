//! O canal a sério, com um agente a fingir. Não precisa de SYSTEM: aqui o dono é quem corre os testes.
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Pipes::{PIPE_READMODE_MESSAGE, SetNamedPipeHandleState};

use super::*;
use crate::windows::system::event;

const SOON: Duration = Duration::from_millis(30);
const PATIENCE: Duration = Duration::from_secs(5);

/// Um nome por teste, para correrem ao mesmo tempo.
pub fn line(name: &str, largest: usize) -> (Line, String) {
    let name = format!(r"\\.\pipe\bindnet-uac-ensaio-{}-{name}", std::process::id());
    (Line::new(open(&name, "D:P(A;;GA;;;OW)", Line::FLAGS, 64 * 1024).unwrap(), largest).unwrap(), name)
}

pub fn agent(name: &str) -> File {
    // Como o agente: depois de sair um, o canal está ocupado até o ajudante voltar a esperar.
    let started = Instant::now();
    let file = loop {
        match File::options().read(true).write(true).open(name) {
            Ok(file) => break file,
            Err(problem) => assert!(started.elapsed() < PATIENCE, "{problem}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    // SAFETY: o canal está aberto.
    assert_ne!(unsafe { SetNamedPipeHandleState(file.as_raw_handle(), &PIPE_READMODE_MESSAGE, std::ptr::null(), std::ptr::null()) }, 0);
    file
}

#[test]
fn it_writes_while_a_read_is_waiting() {
    let (stop, (mut line, name)) = (event().unwrap(), line("duplex", 99));
    let mut agent = agent(&name);
    assert!(line.connect(stop.0).unwrap());
    assert_eq!(line.read(stop.0, SOON), Heard::Nothing);
    let (big, mut got) = (vec![7; 32 * 1024], vec![0; 64 * 1024]);
    assert!(line.write(&big, PATIENCE));
    assert_eq!(agent.read(&mut got).unwrap(), big.len());
    agent.write_all(&[1; 99]).unwrap();
    agent.write_all(&[2; 5]).unwrap();
    assert_eq!(line.read(stop.0, PATIENCE), Heard::Message(vec![1; 99]));
    assert_eq!(line.read(stop.0, PATIENCE), Heard::Message(vec![2; 5]));
}

#[test]
fn what_does_not_fit_closes_it() {
    for size in [100, 101, 5000] {
        let (stop, (mut line, name)) = (event().unwrap(), line(&format!("grande-{size}"), 99));
        let mut agent = agent(&name);
        assert!(line.connect(stop.0).unwrap());
        // Maior do que o canal guarda: o agente só acaba de escrever quando ele fechar.
        let writing = std::thread::spawn(move || _ = agent.write_all(&vec![1; size]));
        assert_eq!(line.read(stop.0, PATIENCE), Heard::Closed, "{size}");
        drop(line);
        writing.join().unwrap();
    }
}

/// Um agente parado não prende o ajudante, e outro pode entrar a seguir.
#[test]
fn an_agent_that_does_not_read_is_left_behind() {
    let (stop, (mut line, name)) = (event().unwrap(), line("parado", 99));
    let still = agent(&name);
    assert!(line.connect(stop.0).unwrap());
    let started = Instant::now();
    while line.write(&[3; 32 * 1024], SOON) {
        assert!(started.elapsed() < PATIENCE);
    }
    line.leave();
    drop(still);
    let next = std::thread::spawn(move || agent(&name));
    assert!(line.connect(stop.0).unwrap());
    let mut next = next.join().unwrap();
    assert!(line.write(&[4; 9], PATIENCE));
    let mut got = [0; 99];
    assert_eq!((next.read(&mut got).unwrap(), got[0]), (9, 4), "nada do anterior");
}

/// Entrar e sair antes de ser atendido não acaba com o canal.
#[test]
fn one_that_left_at_once_does_not_end_it() {
    let (stop, (mut line, name)) = (event().unwrap(), line("apressado", 99));
    drop(agent(&name));
    assert!(line.connect(stop.0).unwrap());
    assert!(matches!(line.read(stop.0, PATIENCE), Heard::Closed));
    line.leave();
    let next = std::thread::spawn(move || agent(&name));
    assert!(line.connect(stop.0).unwrap());
    let _next = next.join().unwrap();
    assert!(line.write(&[4; 9], PATIENCE));
}

#[test]
fn the_end_of_the_prompt_wakes_every_wait() {
    let (stop, go, (mut line, name)) = (event().unwrap(), event().unwrap(), line("fim", 99));
    stop.signal();
    assert!(!line.connect(stop.0).unwrap());
    let _agent = agent(&name);
    assert!(line.connect(go.0).unwrap());
    assert_eq!(line.read(stop.0, PATIENCE), Heard::Stop);
}
