//! O que fazer com cada imagem, e como recomeçar quando a placa ou a ligação falham.
use std::time::{Duration, Instant};

use anyhow::Result;
use windows::Win32::Foundation::HWND;

use super::super::link::Link;
use super::decode::{Decoder, Frame};
use super::{Picture, Sight, Size, Unit};

/// Entre pedidos para recomeçar: cada um para a imagem por instantes.
const REST: Duration = Duration::from_secs(4);
/// Entradas seguidas sem sair nenhuma imagem: a placa parou sem dar erro.
const STUCK: u32 = 120;

pub struct Flow<T: Fn(Sight)> {
    /// `None`: a placa perdeu-se e ainda não voltou.
    pub(super) picture: Option<Picture>,
    window: isize,
    pub(super) room: Size,
    shown: (u32, u32),
    link: Link,
    pub(super) tell: T,
    /// Só uma imagem inteira serve.
    waiting: bool,
    last: u64,
    silent: u32,
    asked: Option<Instant>,
    /// A imagem à vista, até começar a vir outra: com a ligação caída é ela que encolhe.
    pub(super) seen: Option<Frame>,
    pub(super) kept: u32,
}

impl<T: Fn(Sight)> Flow<T> {
    pub fn new(picture: Picture, window: isize, room: Size, link: Link, tell: T) -> Flow<T> {
        let shown = room.get();
        Flow { picture: Some(picture), window, room, shown, link, tell, waiting: true, last: 0, silent: 0, asked: Some(Instant::now()), seen: None, kept: 0 }
    }

    fn again(&mut self, why: &str) {
        if self.asked.is_none_or(|at| at.elapsed() >= REST) {
            self.asked = Some(Instant::now());
            self.link.view(Some(why));
        }
    }

    /// Falta uma imagem inteira e o pedido anterior pode ter-se perdido.
    pub fn ask_if_waiting(&mut self) {
        if self.waiting && self.last > 0 {
            self.restore();
            self.again("sem imagem inteira");
        }
    }

    pub fn fall_behind(&mut self) {
        self.waiting = true;
        self.link.slower();
        self.again("atraso");
    }

    pub fn follow_size(&mut self) {
        self.follow_dock();
        let size = self.room.get();
        if size == self.shown {
            return;
        }
        self.shown = size;
        self.seen = None;
        if let Some(picture) = &mut self.picture
            && let Err(problem) = picture.presenter.resize(size)
        {
            self.fail(&problem);
        }
        // Um ecrã parado não manda outra imagem por si.
        self.waiting = true;
        self.again("o monitor mudou");
    }

    pub fn decode(&mut self, unit: &Unit) -> Option<Frame> {
        // Ao mudar de canal pode chegar uma imagem já ultrapassada.
        if !unit.key && (self.waiting || unit.micros <= self.last) {
            return None;
        }
        self.last = unit.micros;
        // O descodificador tem poucas imagens: não se lhe prende nenhuma a mais.
        self.seen = None;
        match self.picture.as_mut()?.decoder.decode(&unit.data, unit.micros) {
            Ok(Some(frame)) => {
                (self.waiting, self.silent) = (false, 0);
                Some(frame)
            }
            Ok(None) if self.silent < STUCK => {
                (self.waiting, self.silent) = (false, self.silent + 1);
                None
            }
            Ok(None) => {
                self.fail(&anyhow::anyhow!("a placa gráfica deixou de dar imagens"));
                None
            }
            Err(problem) => {
                self.fail(&problem);
                None
            }
        }
    }

    pub(super) fn fail(&mut self, problem: &anyhow::Error) {
        eprintln!("visor: {problem:#}");
        (self.waiting, self.silent, self.seen) = (true, 0, None);
        (self.tell)(Sight::Stopped);
        if let Err(problem) = self.restart() {
            eprintln!("visor: a placa gráfica não voltou: {problem:#}");
        }
        self.again("erro na imagem");
    }

    /// Primeiro só o descodificador; se a placa se perdeu (suspensão, controlador novo), tudo de novo.
    fn restart(&mut self) -> Result<()> {
        if let Some(picture) = &mut self.picture
            && picture.presenter.alive()
        {
            picture.decoder = Decoder::open(picture.presenter.device())?;
            return Ok(());
        }
        // A janela só aceita uma cadeia: a antiga larga-se antes.
        if let Some(old) = self.picture.take() {
            old.release();
        }
        self.restore();
        Ok(())
    }

    fn restore(&mut self) {
        if self.picture.is_none() {
            self.picture = Picture::open(HWND(self.window as *mut _), self.shown).inspect_err(|problem| eprintln!("visor: {problem:#}")).ok();
        }
    }
}
