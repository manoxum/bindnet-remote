use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::screens::Unseated;
use super::{Event, clipboard, files, usage::Usage};
use crate::bulk::{Receiver, Sender};
use crate::input::held::Held;
use crate::ipc::Node;
use crate::link::{Session, Set};
use crate::net::dialer::{self, Places};
use crate::phone::Phone;
use crate::screen::viewer;
use crate::sound::Player;
use crate::wire::frames::{Side, VIEW_STOP};
use crate::wire::messages::Greeting;
use crate::wire::pacts::Pact;

/// Sem gestos durante este tempo, quem não anunciou a entrada deixou de controlar.
const STILL_CONTROLLING: Duration = Duration::from_secs(3);

/// Tarefa que acaba quando se larga.
pub struct Task(AbortHandle);

impl From<AbortHandle> for Task {
    fn from(work: AbortHandle) -> Task {
        Task(work)
    }
}

impl Task {
    pub fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Task {
        Task(tokio::spawn(work).abort_handle())
    }

    pub fn running(&self) -> bool {
        !self.0.is_finished()
    }

    pub fn is(&self, id: tokio::task::Id) -> bool {
        self.0.id() == id
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Um nó com acordo válido e tudo o que está a acontecer com ele.
pub struct Peer {
    pub node: Node,
    pub links: Arc<Set>,
    pub sender: Arc<Sender>,
    pub receiver: Arc<Receiver>,
    pub sending: HashMap<String, Task>,
    pub greeting: Option<Greeting>,
    /// Falta-lhe o PIN do Bindnet; só um HELLO que o diga o abre, e perder o app não.
    pub barred: bool,
    pub phone: Option<Phone>,
    pub phone_screen: Option<(u32, u32)>,
    /// O que está premido no celular por ordem deste computador.
    pub phone_held: Held,
    /// O que ele tem premido neste computador.
    pub held: Held,
    pub entered: bool,
    /// Há um UAC ou uma janela de administrador nele a que este computador responde: os gestos da borda vão assinados.
    pub uac: Option<Box<super::uac::Steering>>,
    /// O UAC dele que se está a ver aqui.
    pub view: Option<Box<super::uac::Viewing>>,
    pub shelf: super::uac::Shelf,
    pub trust: super::uac::Trust,
    /// Desbloquear este Windows com o PIN, a partir da janela daqui.
    pub bolt: super::uac::Bolt,
    /// Quando disse que tem o ecrã seguro à frente (ver `is_walled`).
    pub walled: Option<Instant>,
    /// Quando foi mandado para casa: o que ainda vier dele não conta até voltar a entrar.
    pub sent_home: Option<Instant>,
    pub last_gesture: Option<Instant>,
    /// Ainda não voltou desde que se ligou o programa ou se perdeu a ligação.
    pub lost: bool,
    /// Desde quando a janela aberta espera que ele volte (ver `resume`).
    pub dropped: Option<(Instant, std::time::SystemTime)>,
    /// Quando disse que ia fechar para atualizar.
    pub away: Option<Instant>,
    /// Voltou e há o que repor: espera o PIN ou a senha dele, conferidos por ele.
    pub awaiting_pin: bool,
    pub unseated: Unseated,
    /// Aqui clicou-se «Usar como monitor extra»: vale enquanto ele não se desligar.
    pub offered: bool,
    /// Celular a quem se ofereceu o monitor extra e que ainda não o abriu.
    pub expecting: bool,
    /// Quando se aplicou o último pedido de estado da janela do monitor extra.
    pub stated: Option<tokio::time::Instant>,
    /// Tem em foco uma janela que não aceita os nossos gestos.
    pub blocked: bool,
    /// O pedido ainda não lhe chegou (o app está a abrir).
    pub unsent: bool,
    /// Ecrã deste computador a ser mostrado a ele.
    pub showing: Option<Task>,
    /// O que se lhe mostra é um monitor extra: enquanto for, a borda não o controla.
    pub monitor: bool,
    /// Como monitor extra, pediu também o som.
    pub hears: bool,
    /// Janela aberta aqui com o ecrã dele.
    pub window: Option<(u64, viewer::Screen)>,
    /// O que se disse a essa janela: o meio por onde vem a imagem e a latência dele.
    pub path: Option<(u64, &'static str, Option<u64>)>,
    pub recording: Option<Task>,
    /// Toca aqui o som dele.
    pub player: Player,
    pub usage: Usage,
    pub clip: clipboard::State,
    /// O último pedido de depuração a este celular.
    pub debug: Option<super::debug::Asked>,
    /// A borda daqui por onde ele entrou, enquanto cá está: do outro lado dela está ele.
    pub entered_by: Option<Side>,
    /// O monitor daqui em que entrou, se escolheu um.
    pub screen: Option<u8>,
    /// O visor aberto (ou a abrir) para ele é uma janela solta: sem barra.
    pub frameless: bool,
    /// Carregou-se em «Parar»: a janela aberta dele fica só a ver.
    pub stopped: bool,
    /// O que se lhe mostra é só uma janela daqui.
    pub windowed: bool,
    /// A pessoa daqui emprestou-lhe a janela que mostra, só enquanto a mostrar.
    pub lent: bool,
    /// O visor aberto aqui é de uma janela que ele nos emprestou: os gestos seguem para ele.
    pub borrowed: bool,
    /// «Desfazer espelho» com o visor ainda a abrir: larga-se quando chegar, senão era aceite como
    /// «Ver ecrã». Um visor novo pedido entretanto limpa a marca.
    pub viewer_cancelled: bool,
    /// Desde quando a Esc está premida na janela projetada dele (ver `screens/exit.rs`).
    pub escape: Option<Instant>,
    pub greeted: Vec<u8>,
    places: Arc<Mutex<Places>>,
    _dialer: Task,
}

impl Peer {
    pub fn new(node: Node, dir: &Path, events: &UnboundedSender<Event>) -> Option<Peer> {
        let secret = node.secret()?;
        let links = Set::new(node.issuer);
        links.accept(node.rules());
        let places = Arc::new(Mutex::new(Places { hosts: node.hosts.clone(), bluetooth: String::new() }));
        let clip = clipboard::State::new(&node, dir, links.clone(), events);
        let events = events.clone();
        let connected = move |link| drop(events.send(Event::Connected(Box::new(link))));
        let dialer = Task::spawn(dialer::keep(secret, places.clone(), links.clone(), connected));
        Some(Peer {
            sender: Arc::new(Sender::new(links.clone())),
            receiver: Arc::new(files::receiver(&node, dir, links.clone(), clip.inbound.clone())),
            node,
            links,
            sending: HashMap::new(),
            greeting: None,
            barred: false,
            phone: None,
            phone_screen: None,
            phone_held: Held::default(),
            held: Held::default(),
            entered: false,
            uac: None,
            view: None,
            shelf: Default::default(),
            bolt: Default::default(),
            trust: Default::default(),
            walled: None,
            sent_home: None,
            last_gesture: None,
            lost: true,
            dropped: None,
            away: None,
            awaiting_pin: false,
            unseated: Unseated::default(),
            offered: false,
            expecting: false,
            stated: None,
            blocked: false,
            unsent: false,
            showing: None,
            monitor: false,
            hears: false,
            window: None,
            path: None,
            recording: None,
            player: Player::default(),
            usage: Usage::default(),
            clip,
            debug: None,
            entered_by: None,
            screen: None,
            frameless: false,
            stopped: false,
            windowed: false,
            lent: false,
            borrowed: false,
            viewer_cancelled: false,
            escape: None,
            greeted: vec![],
            places,
            _dialer: dialer,
        })
    }

    pub fn update(&mut self, node: Node) {
        // A sessão de ecrã externo acabou: o monitor acaba com ela.
        if self.node.shows_mine() && !node.shows_mine() {
            self.offered = false;
            if std::mem::take(&mut self.monitor) {
                self.showing = None;
                // O celular ficaria na última imagem, à espera da seguinte.
                if self.node.mobile {
                    // Só o monitor: o que ele nos mostra do ecrã dele continua.
                    self.links.send(VIEW_STOP, br#"{"extend":true}"#.to_vec());
                }
            }
        }
        self.withdraw(&node);
        self.links.accept(node.rules());
        let steering = self.node.enabled;
        self.node = node;
        self.stop_switched(steering);
        self.clip.update(&self.node);
        self.find();
    }

    /// Junta os endereços que ele anuncia aos do emparelhamento.
    pub fn find(&self) {
        let mut places = self.places.lock().unwrap();
        places.hosts.clone_from(&self.node.hosts);
        if let Some(greeting) = &self.greeting {
            places.hosts.extend(greeting.addresses.iter().filter(|address| !self.node.hosts.contains(address)).take(16).cloned());
            places.bluetooth.clone_from(&greeting.bluetooth);
        }
    }

    pub fn connected(&self) -> bool {
        self.greeting.is_some() && !self.links.links().is_empty()
    }

    /// Pede para entrar com uma versão do Bindnet que este emparelhamento já não aceita.
    pub fn is_back_to_old(&self) -> bool {
        self.node.secret().is_some_and(|secret| Pact::of(&secret).is_back_to_old())
    }

    /// Tamanho do ecrã dele, se este computador o pode controlar agora.
    pub fn reachable(&self) -> Option<(f64, f64)> {
        if !self.node.is_mine_to_control() || self.gated() {
            return None;
        }
        let (width, height) = match (self.by_adb(), &self.greeting) {
            (Some(screen), _) => screen,
            (None, Some(greeting)) if greeting.accepts && self.links.of(Session::Control).is_some() => (greeting.width, greeting.height),
            _ => return None,
        };
        (width > 0 && height > 0).then(|| (width.into(), height.into()))
    }

    /// Tamanho do celular, se neste momento se chega a ele por adb: passa à frente do app.
    pub fn by_adb(&self) -> Option<(u32, u32)> {
        self.phone_screen.filter(|_| self.phone.is_some() && self.links.agreed().control.has("usb"))
    }

    /// Dá para ver o ecrã dele daqui, mesmo sem o poder controlar.
    pub fn visible(&self) -> bool {
        let shares = self.node.mobile && self.greeting.as_ref().is_some_and(|greeting| greeting.shares_screen);
        self.reachable().is_some() || self.asks() || self.node.is_mine_to_control() && shares && self.links.of(Session::Control).is_some()
    }

    /// Um celular ligado só para o som, com o app fora do ecrã: não tem onde mostrar nada.
    pub fn out_of_sight(&self) -> bool {
        // Ao partilhar o ecrã anuncia a largura verdadeira mesmo sem o app à frente.
        self.node.mobile && self.greeting.as_ref().is_some_and(|greeting| !greeting.watching.unwrap_or(greeting.width != 0))
    }

    /// Disse que toca o som deste computador.
    pub fn can_speak(&self) -> bool {
        self.greeting.as_ref().is_some_and(|greeting| greeting.speaker)
    }

    pub fn is_my_monitor(&self) -> bool {
        self.monitor && self.showing.is_some()
    }

    pub fn is_controlling_me(&self) -> bool {
        self.entered || !self.held.is_empty() || self.last_gesture.is_some_and(|at| at.elapsed() < STILL_CONTROLLING)
    }

    /// Está a mexer agora: só então a captura daqui se cala, para os gestos dele não saírem
    /// pelas bordas. O ponteiro que deixou cá parado não prende quem está sentado.
    pub fn is_steering_me(&self) -> bool {
        !self.held.is_empty() || self.last_gesture.is_some_and(|at| at.elapsed() < STILL_CONTROLLING)
    }

    /// Atravessou pela borda (não é a janela «Ver ecrã») e sabe voltar para casa quando lho pedirem.
    pub fn yields_to_person(&self) -> bool {
        self.entered && self.greeting.as_ref().is_some_and(|greeting| greeting.yields)
    }

    /// Vê o ecrã principal deste computador.
    pub fn is_watching_me(&self) -> bool {
        self.showing.is_some() && !self.monitor
    }

    pub fn knows_cursors(&self) -> bool {
        self.connected() && self.greeting.as_ref().is_some_and(|greeting| greeting.cursors)
    }

    /// Mostra ele próprio onde anda cada um; os outros só têm o ponteiro que vem na imagem.
    pub fn draws_cursors(&self) -> bool {
        self.is_watching_me() && !self.windowed && self.knows_cursors()
    }

    /// Um é agora monitor do outro. Sem ligação já não conta, mesmo com o monitor guardado.
    pub fn is_projecting(&self) -> bool {
        let shows_his = self.node.uses_mine();
        self.connected() && (self.monitor && self.showing.is_some() || shows_his && self.window.is_some())
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.links.close();
    }
}
