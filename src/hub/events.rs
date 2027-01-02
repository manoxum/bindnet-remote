use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Duration, Instant, interval, sleep_until};

use super::{Hub, Peer, edgedrop};
use crate::input::Input;
use crate::ipc::Ask;
use crate::net::Connected;
use crate::phone::{Device, Screen};
use crate::screen::viewer;

pub enum Event {
    /// Os monitores deste computador, lidos de novo.
    Monitors(Vec<crate::wire::messages::Monitor>),
    /// Acabou o prazo de uma janela à espera do nó.
    GiveUp {
        node: String,
        since: tokio::time::Instant,
    },
    Ask(Ask),
    Connected(Box<Connected>),
    /// O primeiro canal, ou o último, mudou alguma coisa.
    Closed(String),
    Frame {
        node: String,
        kind: u8,
        data: Vec<u8>,
    },
    Input(Input),
    /// Do processo elevado que liga quem vê os UAC, com o número da conversa; vazio: fechou.
    UacEnrol(u64, Vec<u8>),
    /// Quem está sentado a este computador está a usá-lo.
    Person,
    /// Se este computador pode ser controlado agora, ou o que falta.
    Host {
        ready: bool,
        problem: String,
    },
    Devices(Vec<Device>),
    Phone {
        node: String,
        screen: Screen,
    },
    Viewer(viewer::Event),
    /// Algum programa daqui copiou alguma coisa.
    ClipboardChanged,
    /// O que se leu dela, com a vez da cópia.
    Fresh(u64, super::clipboard::Fresh),
    /// Um envio de imagem a um nó acabou por si.
    Shown {
        node: String,
        task: tokio::task::Id,
    },
    /// As saídas de som deste computador, lidas de novo.
    Outputs(crate::sound::Found),
    /// Como a câmara e o micro de um celular podem aparecer aqui.
    Support(crate::devices::support::Support),
    /// Um deles começou ou acabou.
    Cards,
    /// Os testes espreitam o centro por aqui.
    #[cfg(test)]
    Look(Box<dyn FnOnce(&mut Hub) + Send>),
    /// O arrasto de uma janela daqui, ou o que lhe aconteceu depois de solta.
    Window(crate::appwindow::system::Moved),
    /// O ícone da aplicação da janela que se mostra, já lido.
    Iconed {
        node: String,
        window: isize,
        preview: crate::preview::Preview,
    },
    /// A pessoa daqui respondeu (ou deixou passar o prazo) ao empréstimo de uma janela.
    Consented {
        id: u32,
        yes: bool,
    },
    /// Ficheiros copiados aqui, ou um lote deles a chegar de um nó.
    Clip {
        node: String,
        news: super::clipboard::News,
    },
    /// Ficheiros largados na borda deste computador, para o nó desse lado.
    Thrown {
        node: String,
        paths: Vec<std::path::PathBuf>,
    },
    /// A faixa fechou sem que nenhum arrasto lá entrasse.
    StripUnused,
    /// Apanhou-se o arrasto de cá, já cancelado.
    Caught {
        node: String,
        paths: Vec<std::path::PathBuf>,
    },
    /// A miniatura do que se oferece ficou pronta.
    Previewed {
        node: String,
        batch: u32,
        preview: crate::preview::Preview,
    },
    /// A referência de um nó foi largada (`None`: desistiu-se).
    Landed {
        node: String,
        batch: u32,
        spot: Option<crate::dropzone::Spot>,
    },
    /// Ficheiros já guardados a arrastar para a aplicação onde se largaram; `None`: acabou.
    Deliver(Option<(String, crate::dropzone::Aim, Vec<std::path::PathBuf>)>),
    /// Um arrasto de ficheiros daqui levado até à borda: vai continuar no nó desse lado.
    Carried {
        node: String,
        paths: Vec<std::path::PathBuf>,
    },
    /// A origem do arrasto neste computador está (ou não) debaixo do cursor.
    DragReady {
        node: String,
        ready: bool,
    },
    /// Texto copiado neste computador, para um nó.
    Copied {
        node: String,
        text: String,
    },
}

/// Canal que embrulha o que recebe num acontecimento.
pub fn forward<T: Send + 'static>(events: &UnboundedSender<Event>, wrap: impl Fn(T) -> Event + Send + 'static) -> UnboundedSender<T> {
    let (send, mut receive) = unbounded_channel();
    let events = events.clone();
    tokio::spawn(async move {
        while let Some(value) = receive.recv().await {
            if events.send(wrap(value)).is_err() {
                return;
            }
        }
    });
    send
}

impl Hub {
    /// Corre até o programa que o lançou fechar.
    pub async fn run(mut self, mut events: UnboundedReceiver<Event>) {
        let mut ticks = interval(Duration::from_secs(1));
        let mut holds = interval(crate::hub::crowd::CONFIRM_EVERY);
        loop {
            let due = self.room.due();
            let moves = self.peers.values().filter_map(Peer::moves_due).min();
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Some(event) => {
                        let before = self.in_use();
                        self.handle(event);
                        self.tell_changes(before);
                    }
                    None => return,
                },
                _ = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => self.settle_room(),
                _ = sleep_until(moves.unwrap_or_else(Instant::now)), if moves.is_some() => self.peers.values_mut().for_each(Peer::send_moves),
                _ = ticks.tick() => self.tick(),
                _ = holds.tick() => self.holds_tick(),
            }
        }
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Frame { node, kind, data } => self.frame(&node, kind, data),
            Event::Input(input) => self.input(input),
            Event::Person => self.person_here(),
            Event::Ask(Ask::Config(config)) => self.configure(config),
            Event::Ask(Ask::Send { id, node, path, name }) => self.send_file(id, &node, path, name),
            Event::Ask(Ask::Cancel { id }) => self.cancel_file(&id),
            Event::Ask(Ask::Unlocked { node, result }) => self.proof_answered(&node, result),
            Event::Ask(Ask::Extend { node }) => self.offer_monitor(&node),
            Event::Ask(Ask::Unextend { node }) => self.stop_monitor(&node),
            Event::Ask(Ask::Project { node, monitor }) => self.project_monitor(&node, &monitor),
            Event::Ask(Ask::Unproject { monitor }) => self.unproject_monitor(&monitor),
            Event::Ask(Ask::WindowState { node, state }) => self.ask_window_state(&node, &state),
            Event::Ask(Ask::EndAll) => self.end_all_sessions(),
            Event::Ask(Ask::Unmirror) => self.unmirror(),
            Event::Ask(Ask::Retry) => self.retry(),
            Event::Ask(Ask::StopProjected { node }) => self.stop_shown_projected(&node),
            Event::Ask(Ask::UacWatch { node }) => self.uac_watch(&node),
            Event::Ask(Ask::UacForget) => self.uac_forget(),
            Event::Ask(Ask::UacPin { node, word }) => self.uac_pin(&node, word.trim()),
            Event::Ask(Ask::UacAdmit { node }) => self.uac_admit(&node),
            Event::Ask(Ask::UacTake { node, part }) => self.uac_take(Some(&node), part),
            Event::Ask(Ask::UacClear) => self.uac_take(None, super::uac::Part::All),
            Event::UacEnrol(turn, message) => self.uac_enrol_here(turn, &message),
            Event::Connected(link) => self.connect(*link),
            Event::Closed(node) => self.closed(&node),
            Event::Host { ready, problem } => {
                self.note_host(ready, &problem);
                (self.ready, self.problems.host) = (ready, problem);
                self.arrange();
            }
            Event::Devices(devices) => {
                self.open_cables(&devices);
                self.devices = devices;
                self.arrange();
            }
            Event::Phone { node, screen } => {
                let Some(peer) = self.peers.get_mut(&node) else { return };
                let before = peer.by_adb().is_some();
                peer.phone_screen = screen;
                if before != peer.by_adb().is_some() {
                    self.pilot.forget(&node);
                    self.view_again(&node);
                }
                self.arrange();
            }
            Event::Monitors(found) => {
                self.monitors = found;
                self.lay_out(false);
                self.arrange();
            }
            Event::Viewer(event) => self.window(event),
            Event::ClipboardChanged => self.clipboard_changed(),
            Event::Fresh(turn, fresh) => self.fresh_copy(turn, fresh),
            Event::Shown { node, task } => self.view_ended(&node, task),
            Event::GiveUp { node, since } => self.give_up(&node, since),
            Event::Outputs(found) => {
                self.sound.found(found);
                self.arrange();
            }
            Event::Support(found) => {
                self.deck.support = Some(found);
                self.tell(false);
            }
            Event::Cards => self.tell(false),
            #[cfg(test)]
            Event::Look(look) => look(self),
            Event::Copied { node, text } => self.offer_clipboard(&node, text),
            Event::Clip { node, news } => self.clip_news(&node, news),
            Event::Window(moved) => self.window_moved(moved),
            Event::Iconed { node, window, preview } => self.iconed(&node, window, preview),
            Event::Consented { id, yes } => self.consented(id, yes),
            Event::Thrown { node, paths } => self.throw_files(&node, paths),
            Event::StripUnused => self.strip_unused(),
            Event::Caught { node, paths } => self.caught(node, paths),
            Event::Previewed { node, batch, preview } => self.previewed(&node, batch, preview),
            Event::Landed { node, batch, spot } => self.ghost_landed(&node, batch, spot),
            Event::Deliver(found) => self.deliver(found),
            Event::Carried { node, paths } => self.carry_out(node, paths),
            Event::DragReady { node, ready } => self.drag_ready(&node, ready),
        }
    }

    fn input(&mut self, input: Input) {
        if self.note_input(&input) {
            return;
        }
        match input {
            Input::Problem(problem) => self.problems.capture = problem,
            Input::Blocked(on) => self.blocked_here(on),
            Input::Uac(challenge) => self.uac_here(challenge),
            Input::UacView(message) => return self.uac_view_here(message),
            Input::Unlock(answer) => return self.unlock_answered(answer),
            Input::Screen(area) => {
                self.size = (area.width as u32, area.height as u32);
                self.pilot.area = Some(area);
                self.refresh_monitors();
            }
            input => {
                let pushed = if let Input::Activated { side, .. } = input { Some(side) } else { None };
                let before = self.pilot.target();
                let gesture = edgedrop::gesture_of(&input);
                self.pilot.handle(input, &mut self.peers);
                let now = self.pilot.target();
                if before != now {
                    self.crossed(before, now);
                }
                if let Some(side) = pushed
                    && !self.pull_crosses(side)
                {
                    if self.pilot.target().is_some() {
                        self.pull_gone();
                    }
                    self.probe_edge(side);
                }
                self.carry_follows(gesture);
                return;
            }
        }
        self.tell(false);
    }
}
