//! O agente diz que um acordo acabou, ou que a pessoa retirou uma parte, e tira-se a autorização a esse computador. Não há maneira de dar nada por aqui.
use std::time::Duration;

use bindnet_uac::{PublicKey, Taken, fingerprint, retired};
use windows_sys::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use crate::windows::pipe::{Heard, Line, retire_line};
use crate::windows::registry::grant;
use crate::windows::{Result, log};

const PATIENCE: Duration = Duration::from_secs(2);
/// Entre tentativas de abrir o canal, se outro programa tiver o nome ocupado.
const AGAIN: u32 = 10_000;

pub fn run(stop: HANDLE) {
    // SAFETY: o acontecimento vive até este fio acabar.
    while unsafe { WaitForSingleObject(stop, 0) } == WAIT_TIMEOUT {
        match retire_line() {
            // SAFETY: sem argumentos.
            Ok(mut line) => serve(&mut line, stop, |session| session == Some(unsafe { WTSGetActiveConsoleSessionId() }), withdraw),
            Err(problem) => log::once(&format!("retirar acessos: {problem}")),
        }
        // SAFETY: como acima.
        unsafe { WaitForSingleObject(stop, AGAIN) };
    }
}

fn withdraw(what: Taken, key: PublicKey) -> Result {
    if grant::withdraw(&key, what)? {
        log::line(&format!("na projeção: retirado a {} ({what:?})", fingerprint(&key)));
    }
    Ok(())
}

/// Atende um de cada vez até `stop`, ou até o canal falhar.
fn serve(line: &mut Line, stop: HANDLE, ours: impl Fn(Option<u32>) -> bool, mut withdraw: impl FnMut(Taken, PublicKey) -> Result) {
    while let Ok(true) = line.connect(stop) {
        if ours(line.session())
            && let Heard::Message(message) = line.read(stop, PATIENCE)
            && let Some((what, key)) = retired(&message)
        {
            line.write(&[u8::from(withdraw(what, key).is_ok())], PATIENCE);
            // Largar já deitava fora a resposta por ler: espera-se que ele feche.
            line.read(stop, PATIENCE);
        }
        line.leave();
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::sync::Mutex;

    use bindnet_uac::{RETIRE_SIZE, retire};

    use super::*;
    use crate::windows::pipe::tests::line;
    use crate::windows::system::event;

    /// Quem é de outra sessão pode ser largado logo ao entrar: aqui isso não é uma falha.
    fn enter(name: &str) -> File {
        loop {
            if let Ok(file) = File::options().read(true).write(true).open(name) {
                return file;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Com o serviço a correr noutro fio, faz os pedidos e diz o que ele respondeu e o que retirou.
    fn asked(name: &str, ours: bool, messages: &[Vec<u8>]) -> (Vec<Option<u8>>, Vec<(Taken, PublicKey)>) {
        let (stop, taken) = (event().unwrap(), Mutex::new(vec![]));
        let answers = std::thread::scope(|scope| {
            let (end, taken) = (stop.0 as usize, &taken);
            let (send, ready) = std::sync::mpsc::channel();
            scope.spawn(move || {
                let (mut line, pipe) = line(name, RETIRE_SIZE);
                send.send(pipe).unwrap();
                let withdraw = |what, key| {
                    taken.lock().unwrap().push((what, key));
                    if key == [9; 32] { Err("não".into()) } else { Ok(()) }
                };
                serve(&mut line, end as HANDLE, |session| ours && session.is_some(), withdraw);
            });
            let pipe = ready.recv().unwrap();
            let ask = |message: &Vec<u8>| {
                let (mut agent, mut answer) = (enter(&pipe), [7]);
                let _ = agent.write_all(message);
                agent.read_exact(&mut answer).ok().map(|()| answer[0])
            };
            let answers = messages.iter().map(ask).collect();
            stop.signal();
            answers
        });
        (answers, taken.into_inner().unwrap())
    }

    #[test]
    fn it_only_takes_away_and_goes_on_serving() {
        let (other, large) = (vec![5; RETIRE_SIZE], vec![1; RETIRE_SIZE + 1]);
        let (answers, taken) =
            asked("retirar", true, &[retire(&[1; 32], Taken::All), other, large, retire(&[9; 32], Taken::View), retire(&[3; 32], Taken::Unlock)]);
        assert_eq!(answers, [Some(1), None, None, Some(0), Some(1)]);
        assert_eq!(taken, [(Taken::All, [1; 32]), (Taken::View, [9; 32]), (Taken::Unlock, [3; 32])]);
    }

    #[test]
    fn another_session_is_turned_away() {
        assert_eq!(asked("retirar-outra", false, &[retire(&[1; 32], Taken::All)]), (vec![None], vec![]));
    }
}
