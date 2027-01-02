//! Um canal em que se lê e escreve ao mesmo tempo, e em que nenhuma espera é sem fim. Com a leitura à espera, o outro
//! (`Pipe`) não deixava mandar imagens.
mod turn;

use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, GetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile, WriteFile};
use windows_sys::Win32::System::IO::GetOverlappedResult;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, DisconnectNamedPipe, GetNamedPipeClientSessionId};

use crate::windows::Result;
use crate::windows::system::{Handle, failed};
use turn::{Turn, Waited};

#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Message(Vec<u8>),
    Nothing,
    /// O pedido saiu.
    Stop,
    /// O agente fechou, ou mandou mais do que cabe.
    Closed,
}

pub struct Line {
    read: Turn,
    write: Turn,
    /// Nunca dá sinal: para esperar só pelo canal.
    never: Turn,
    buffer: Box<[u8]>,
    /// O último a fechar.
    pipe: Handle,
}

impl Drop for Line {
    fn drop(&mut self) {
        self.read.cancel(self.pipe.0);
        self.write.cancel(self.pipe.0);
    }
}

impl Line {
    pub const FLAGS: u32 = FILE_FLAG_OVERLAPPED;

    /// `largest`: o maior que o outro lado manda.
    pub fn new(pipe: Handle, largest: usize) -> Result<Self> {
        // Um byte a mais, para uma mensagem maior não passar por uma certa.
        Ok(Self { read: Turn::new()?, write: Turn::new()?, never: Turn::new()?, buffer: vec![0; largest + 1].into(), pipe })
    }

    /// Espera pelo agente. `Ok(false)`: o pedido saiu antes.
    pub fn connect(&mut self, stop: HANDLE) -> Result<bool> {
        let about = self.read.fresh();
        // SAFETY: a estrutura vive com o canal, e só se larga depois de a operação acabar.
        let (done, why) = unsafe { (ConnectNamedPipe(self.pipe.0, about) != 0, GetLastError()) };
        // O segundo: entrou e já saiu. Quem chama dá por isso logo a seguir, e espera pelo próximo.
        if done || why == ERROR_PIPE_CONNECTED || why == ERROR_NO_DATA {
            return Ok(true);
        }
        if why != ERROR_IO_PENDING {
            return Err(failed("esperar pelo agente"));
        }
        self.read.pending = true;
        if let Waited::Done = self.read.wait(stop, None) {
            return self.finish_read().map(|_| true).ok_or_else(|| failed("esperar pelo agente"));
        }
        self.read.cancel(self.pipe.0);
        Ok(false)
    }

    /// Quantos bytes trouxe a operação que acabou.
    fn finish_read(&mut self) -> Option<usize> {
        let mut moved = 0;
        self.read.pending = false;
        // SAFETY: a operação já acabou; não se espera.
        (unsafe { GetOverlappedResult(self.pipe.0, &*self.read.about, &mut moved, 0) } != 0).then_some(moved as usize)
    }

    /// A mensagem seguinte. A leitura fica à espera entre chamadas.
    pub fn read(&mut self, stop: HANDLE, patience: Duration) -> Heard {
        if !self.read.pending {
            let about = self.read.fresh();
            // SAFETY: o tampão e a estrutura vivem com o canal, e não se mexe neles enquanto a leitura durar.
            let done = unsafe { ReadFile(self.pipe.0, self.buffer.as_mut_ptr(), self.buffer.len() as u32, std::ptr::null_mut(), about) };
            // SAFETY: sem argumentos.
            if done == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
                return Heard::Closed;
            }
            self.read.pending = true;
        }
        match self.read.wait(stop, Some(patience)) {
            Waited::Done => match self.finish_read() {
                Some(size) if size < self.buffer.len() => Heard::Message(self.buffer[..size].to_vec()),
                _ => Heard::Closed,
            },
            Waited::Stop => Heard::Stop,
            Waited::Late => Heard::Nothing,
        }
    }

    /// `false`: o agente não leu a tempo, ou fechou. Não se corta a meio por o pedido sair: faltava um pedaço, e quem
    /// vê já não acreditava no fim.
    pub fn write(&mut self, message: &[u8], patience: Duration) -> bool {
        let about = self.write.fresh();
        // SAFETY: a mensagem vive até esta função voltar, e antes disso a escrita acaba ou anula-se.
        let done = unsafe { WriteFile(self.pipe.0, message.as_ptr(), message.len() as u32, std::ptr::null_mut(), about) };
        // SAFETY: sem argumentos.
        if done == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
            return false;
        }
        self.write.pending = true;
        if !matches!(self.write.wait(self.never.done.0, Some(patience)), Waited::Done) {
            self.write.cancel(self.pipe.0);
            return false;
        }
        let mut moved = 0;
        self.write.pending = false;
        // SAFETY: a operação já acabou.
        unsafe { GetOverlappedResult(self.pipe.0, &*self.write.about, &mut moved, 0) != 0 && moved as usize == message.len() }
    }

    /// A sessão do Windows de quem entrou.
    pub fn session(&self) -> Option<u32> {
        let mut session = 0;
        // SAFETY: o canal é nosso.
        (unsafe { GetNamedPipeClientSessionId(self.pipe.0, &mut session) } != 0).then_some(session)
    }

    /// Larga este agente, para poder entrar outro.
    pub fn leave(&mut self) {
        self.read.cancel(self.pipe.0);
        // SAFETY: o canal é nosso.
        unsafe { DisconnectNamedPipe(self.pipe.0) };
    }
}
