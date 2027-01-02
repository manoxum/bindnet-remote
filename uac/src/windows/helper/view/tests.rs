//! Do pedido ao clique pelo canal verdadeiro do Windows, com um ecrã a fingir: não se abre nenhum UAC nem se mexe no rato.
use std::io::{Read, Write};

use bindnet_uac::view::{Act, Board, Look, MAX_PIECE, Picture, Prompt, Reply, Seen, Stage, Watch, view};
use bindnet_uac::{Desktop, Identity, Key, Refused};

use super::*;
use crate::windows::pipe::tests::{agent, line};
use crate::windows::system::event;

const ONE: Prompt = Prompt { process: 1, born: 2, window: 3 };

struct Fake {
    look: Look,
    acts: Vec<String>,
}

impl Stage for Fake {
    fn look(&mut self) -> std::result::Result<Option<Look>, Refused> {
        Ok(Some(self.look.clone()))
    }

    fn local(&mut self) -> bool {
        false
    }

    fn act(&mut self, _: Prompt, act: &Act) -> bool {
        self.acts.push(format!("{act:?}"));
        true
    }
}

fn look() -> Look {
    let bgra: Vec<u8> = (0..456 * 376u32).flat_map(|at| (at.wrapping_mul(2_654_435_761)).to_le_bytes()).collect();
    let desktop = Desktop { secure: true, consent: true, unlocked: true, ..Desktop::default() };
    let watch = Watch { desktop, focus: Some(ONE), covers: false, menu: false };
    Look::taken(&watch, Picture::captured(456, 376, &bgra).unwrap(), &watch).unwrap()
}

#[test]
fn from_the_prompt_to_the_click_through_the_real_pipe() {
    let (own, other) = (Identity::generate().unwrap().0, Identity::generate().unwrap().0);
    let (pinned, viewer) = (own.public(), other.public());
    let (stop, (mut line, name)) = (event().unwrap(), line("conversa", LARGEST));
    let agent = agent(&name);
    let end = stop.0 as usize;
    let seen = std::thread::spawn(move || {
        let (mut agent, mut buffer) = (agent, vec![0; MAX_PIECE + 1024]);
        let mut read = |agent: &mut std::fs::File| {
            agent.read(&mut buffer).map(|size| {
                let (length, message) = buffer[..size].split_first_chunk::<4>().unwrap();
                assert_eq!(u32::from_be_bytes(*length) as usize, message.len());
                message.to_vec()
            })
        };
        let challenge = read(&mut agent).unwrap();
        let offer = read(&mut agent).unwrap();
        let (answer, mut channel) = view(&other, &pinned, &challenge, &offer, Instant::now()).unwrap();
        agent.write_all(&answer).unwrap();
        let (mut board, mut said, mut armed) = (Board::default(), vec![], None::<Instant>);
        while let Ok(message) = read(&mut agent) {
            let now = Instant::now();
            let mut reply = vec![];
            match board.take(&channel.open(&message, now).unwrap()).unwrap() {
                Seen::Picture(number) => {
                    agent.write_all(&channel.seal(&Reply::Shown(number).write(), now).unwrap()).unwrap();
                    (reply, armed) = (Reply::Arm(number).write(), Some(now));
                }
                Seen::Over => return (said, true),
                Seen::Refused => said.push("recusado"),
                _ if armed.take_if(|at| at.elapsed() > Duration::from_millis(900)).is_some() => {
                    reply = Reply::Press(1, Key::Escape).write();
                    said.push("respondido");
                }
                _ if said.len() == 1 => {
                    said.push("à espera do fim");
                    // SAFETY: o acontecimento vive até ao fim do teste.
                    unsafe { windows_sys::Win32::System::Threading::SetEvent(end as _) };
                }
                _ => {}
            }
            agent.write_all(&channel.seal(&reply, now).unwrap()).unwrap();
        }
        (said, false)
    });
    assert!(line.connect(stop.0).unwrap());
    let challenge = challenge().unwrap();
    let mut offer = Offer::new(&own, &challenge, vec![viewer], Instant::now()).unwrap();
    let (who, channel) = greet(&mut line, &mut offer, &challenge, stop.0).unwrap();
    assert_eq!(who, viewer);
    let (mut talk, mut screen) = (Talk::new(channel), Fake { look: look(), acts: vec![] });
    exchange(&mut line, &mut talk, &mut screen, stop.0);
    assert_eq!(talk.count().done, 1);
    goodbye(&mut line, talk);
    assert_eq!(seen.join().unwrap(), (vec!["respondido", "à espera do fim"], true));
    assert_eq!(screen.acts, ["Press(Escape)"]);
}
