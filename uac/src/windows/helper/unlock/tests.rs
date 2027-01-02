use std::io::{Read, Write};
use std::sync::mpsc::channel;

use bindnet_uac::lock::ASK_SIZE;

use super::*;
use crate::windows::pipe::tests::{agent, line};

#[test]
fn each_message_has_one_answer_and_another_agent_may_come() {
    let stop = event().unwrap();
    std::thread::scope(|scope| {
        let (end, (send, ready)) = (stop.0 as usize, channel());
        scope.spawn(move || {
            let (mut line, name) = line("desbloquear", ASK_SIZE);
            send.send(name).unwrap();
            serve(&mut line, end as HANDLE, |message| if message == [1] { vec![] } else { message.to_vec() });
        });
        let name = ready.recv().unwrap();
        for _ in 0..2 {
            let mut agent = agent(&name);
            for (message, answer) in [(&[7, 7][..], &[0, 0, 0, 2, 7, 7][..]), (&[1], &[0, 0, 0, 0])] {
                agent.write_all(message).unwrap();
                let mut got = [0; 64];
                let size = agent.read(&mut got).unwrap();
                assert_eq!(&got[..size], answer);
            }
        }
        stop.signal();
    });
}
