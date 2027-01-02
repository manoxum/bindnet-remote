//! O que o rato e o teclado fazem: sair daqui, andar de nó em nó e voltar.
use std::collections::BTreeMap;

use super::place::Place;
use super::speed::factor;
use super::{Away, Pilot};
use crate::hub::Peer;
use crate::input::Input;
use crate::input::edge::{RETURN_PUSH, Visit};
use crate::input::grid::{self, Cell};
use crate::input::keys;
use crate::phone::Gain;
use crate::wire::frames::{self, BUTTON, ENTER, KEY, LEAVE, MOTION, SCROLL, Side};

/// Num celular o cursor calculado é aproximado: sai dele só com um empurrão.
const PHONE_PUSH: f64 = 80.0;

impl Pilot {
    pub fn handle(&mut self, input: Input, peers: &mut BTreeMap<String, Peer>) {
        if let Input::Activated { side, x, y } = input {
            return self.leave_home(side, x, y, peers);
        }
        if let Input::Motion(dx, dy) = input {
            return self.travel(dx, dy, peers);
        }
        let Some(peer) = self.away.as_ref().and_then(|away| peers.get_mut(&away.node)) else { return };
        match input {
            Input::Button(code, down) => {
                self.unshove(down);
                self.press(code, down);
                peer.steer(BUTTON, frames::code(code, down));
            }
            Input::Scroll(dx, dy) => peer.steer(SCROLL, frames::scroll(dx, dy)),
            Input::Key(code, down) => {
                let escape =
                    code == keys::HOME && self.held.contains(&[keys::LEFT_CTRL, keys::RIGHT_CTRL]) && self.held.contains(&[keys::LEFT_ALT, keys::RIGHT_ALT]);
                if escape && down {
                    return self.come_home(peer, None, "Ctrl+Alt+Home");
                }
                // A repetição é feita do outro lado, enquanto a tecla estiver premida.
                if down && self.held.contains(&[code]) {
                    return;
                }
                self.held.set(code, down);
                peer.steer(KEY, frames::code(code, down));
            }
            Input::Deactivated => {
                peer.drive(LEAVE, vec![]);
                self.held.release();
                self.away = None;
                self.tell_suspended();
                self.announce();
            }
            Input::Motion(..)
            | Input::Activated { .. }
            | Input::Screen(_)
            | Input::Problem(_)
            | Input::Blocked(_)
            | Input::Uac(_)
            | Input::UacView(_)
            | Input::Unlock(_)
            | Input::Note(_) => {}
        }
    }

    fn leave_home(&mut self, side: Side, x: f64, y: f64, peers: &mut BTreeMap<String, Peer>) {
        let (from, area) = self.screen_at(side, x, y);
        let at = area.along(side, x, y);
        let back = area.inside(side, at);
        // Um aviso de borda que já vinha a caminho quando o ecrã foi coberto.
        if self.covered {
            return self.release(Some(back), "o único ecrã está a projetar");
        }
        self.edge = Some(from);
        // Com o ecrã seguro à frente não se entra: passa-se adiante, como por um desligado.
        let found: BTreeMap<_, _> = self.targets(peers).into_iter().filter(|(_, target)| !target.peer.is_walled()).collect();
        let nodes: Vec<Cell> = found.keys().copied().collect();
        let screens: Vec<Cell> = self.screens().into_iter().map(|(cell, _)| cell).collect();
        let chosen = grid::step(&nodes, &screens, from, side, at).map(|(cell, entry)| (cell, entry, Place::of(&found[&cell])));
        match chosen.filter(|_| !self.suspended) {
            Some((cell, entry, place)) => self.visit(peers, place, cell, side, entry, back),
            None => match self.beyond(&nodes, from, side).filter(|_| !self.suspended) {
                Some((_, there)) => self.release(Some(there.inside(side.opposite(), at)), "passou para o monitor seguinte da grelha"),
                None => self.release(Some(back), self.nowhere()),
            },
        }
    }

    /// Entra num nó pela borda virada para onde se vinha.
    fn visit(&mut self, peers: &mut BTreeMap<String, Peer>, place: Place, cell: Cell, side: Side, at: f64, from: (f64, f64)) {
        let Some(peer) = self.enterable(peers, &place.node, from) else { return };
        let hop = if self.away.is_some() { ", a partir de outro nó" } else { "" };
        eprintln!("rato passa para {} (borda {side:?}{hop})", peer.node.name);
        // Pelo app o cursor é o que aqui se conta, sem a aceleração do Android.
        let phone = peer.by_adb().is_some();
        let door = side.opposite();
        // Num ladrilho largo, cada ecrã ao lado entra na sua parte.
        let at = place.span.enter(cell, door, at);
        peer.pause_signing();
        peer.drive(ENTER, frames::enter(door, (at * 65535.0) as u16, place.screen));
        let visit = Visit::enter(door, place.size.0, place.size.1, at, if phone { PHONE_PUSH } else { RETURN_PUSH });
        self.unshove(true);
        self.away = Some(Away { node: place.node, span: place.span, screen: place.screen, visit, gain: phone.then(Gain::new), from });
    }

    fn travel(&mut self, dx: f32, dy: f32, peers: &mut BTreeMap<String, Peer>) {
        let Some(away) = &mut self.away else { return };
        let speed = peers.get(&away.node).map_or(1.0, |peer| factor(peer.node.pointer_speed, peer.node.mobile));
        let (dx, dy) = (dx * speed, dy * speed);
        let (x, y) = (f64::from(dx), f64::from(dy));
        let (x, y) = away.gain.as_mut().map_or((x, y), |gain| gain.apply(x, y));
        let before = away.visit.position();
        away.visit.firm = !self.held.buttons();
        let out = away.visit.step(x, y);
        // Num monitor separado o movimento pára na borda: o vizinho do sistema não conta.
        let (dx, dy) = match away.screen {
            Some(_) => ((away.visit.position().0 - before.0) as f32, (away.visit.position().1 - before.1) as f32),
            None => (dx, dy),
        };
        let (node, span, toward) = (away.node.clone(), away.span, away.visit.toward(x, y));
        let screens = self.screens();
        let dragging = self.held.buttons();
        let beyond = out.filter(|_| !dragging || self.holds_primary()).and_then(|(side, at)| {
            let found = self.targets(peers);
            let (from, at) = span.leave(side, at);
            // As células do próprio ladrilho não são vizinhas dele.
            let own: Vec<Cell> = span.cells().collect();
            let all: Vec<Cell> = found.keys().copied().chain(screens.iter().map(|screen| screen.0)).filter(|cell| !own.contains(cell)).collect();
            let (there, entry) = grid::step(&all, &[], from, side, at)?;
            let home = screens.iter().find(|screen| screen.0 == there).map(|screen| screen.1);
            Some((side, entry, there, home, found.get(&there).filter(|target| !target.peer.is_walled()).map(Place::of)))
        });
        self.note_drag(dragging, toward, beyond.as_ref().is_some_and(|found| found.3.is_some()));
        // A arrastar, a borda não conta: largava-se a meio.
        let next = beyond.filter(|_| !dragging);
        let Some(peer) = peers.get_mut(&node) else { return };
        match next {
            Some((side, at, _, Some(area), _)) => self.come_home(peer, Some(area.inside(side.opposite(), at)), "empurrão de volta a casa"),
            Some((side, at, there, None, Some(place))) => {
                peer.drive(LEAVE, vec![]);
                self.held.release();
                let from = self.away.as_ref().map(|away| away.from).unwrap_or_default();
                self.visit(peers, place, there, side, at, from);
            }
            _ => peer.steer(MOTION, frames::motion(dx, dy)),
        }
    }

    /// Volta a este computador, em `at` ou onde se tinha saído.
    pub(super) fn come_home(&mut self, peer: &mut Peer, at: Option<(f64, f64)>, why: &str) {
        peer.drive(LEAVE, vec![]);
        let Some(away) = self.away.take() else { return };
        self.release(Some(at.unwrap_or(away.from)), why);
    }
}
