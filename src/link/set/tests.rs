use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::advance;

use super::Set;
use crate::link::{Link, Medium};
use crate::wire::conn::Secret;
use crate::wire::frames::{HELD, KEY, MOTION, PING, PONG, code, codes, motion};
use crate::wire::pacts::Pact;

/// Os dois lados de um canal, sem nada a passar sozinho.
struct Pair {
    near: Arc<Link>,
    far: Arc<Link>,
}

type Frames = Vec<(u8, Vec<u8>)>;

struct Scene {
    sender: Arc<Set>,
    receiver: Arc<Set>,
    done: Mutex<Frames>,
}

impl Scene {
    fn new() -> Scene {
        Scene { sender: Set::new(true), receiver: Set::new(false), done: Mutex::default() }
    }

    fn open(&self, name: &str, resumes: bool) -> Pair {
        let end = |dialed| Link::new(Medium { kind: "network", name: name.into() }, name.into(), name.into(), dialed);
        let pair = Pair { near: end(true), far: end(false) };
        let pact = Pact::of(&Secret { id: [79; 16], key: [1; 32], issuer: true });
        pair.near.introduced(if resumes { br#"{"resumes":true}"# } else { b"{}" }, &pact);
        assert!(self.sender.add(pair.near.clone()) && self.receiver.add(pair.far.clone()));
        pair
    }

    /// O que está na fila sai para o ar.
    fn fly(&self, pair: &Pair) -> Frames {
        std::iter::from_fn(|| pair.near.queue.between(1 << 20, false)).collect()
    }

    fn land(&self, pair: &Pair, frames: Frames) {
        for (kind, data) in frames {
            match kind {
                PING => pair.near.arrived(PONG, data, &mut |_, _| {}),
                _ => self.receiver.deliver(&pair.far, kind, data, |data| self.done.lock().unwrap().push((kind, data))),
            }
        }
    }

    /// O que se fez do outro lado, sem o HELD de cada troca.
    fn gestures(&self) -> Frames {
        self.done.lock().unwrap().iter().filter(|(kind, _)| *kind != HELD).cloned().collect()
    }
}

/// Largada enquanto não havia canal: o HELD do canal seguinte já não a pode voltar a carregar.
#[tokio::test(start_paused = true)]
async fn a_key_released_with_no_link_is_not_pressed_again() {
    let scene = Scene::new();
    let first = scene.open("a", true);
    assert!(scene.sender.send(KEY, code(46, true)));
    scene.land(&first, scene.fly(&first));
    first.near.close();
    assert!(!scene.sender.send(KEY, code(46, false)));
    let second = scene.open("b", true);
    assert!(scene.sender.send(MOTION, motion(1.0, 0.0)));
    scene.land(&second, scene.fly(&second));
    let held: Vec<_> = scene.done.lock().unwrap().iter().filter(|(kind, _)| *kind == HELD).map(|(_, data)| data.clone()).collect();
    assert_eq!(held.last(), Some(&codes([])));
}

fn key(key: u16, down: bool) -> (u8, Vec<u8>) {
    (KEY, code(key, down))
}

/// Uma tecla chegou sem confirmação, outra ficou no ar e a terceira nem saiu: no canal novo fazem-se
/// todas, por ordem, uma só vez, e o que ainda chegar pelo antigo não conta.
#[tokio::test(start_paused = true)]
async fn no_gesture_is_lost_or_repeated_when_a_link_goes_quiet() {
    let scene = Scene::new();
    let first = scene.open("a", true);
    let send = |(kind, data)| assert!(scene.sender.send(kind, data));
    send(key(30, true));
    first.near.ask();
    let confirmed = scene.fly(&first);
    scene.land(&first, confirmed);
    send(key(30, false));
    let arrived = scene.fly(&first);
    scene.land(&first, arrived);
    send(key(31, true));
    send((MOTION, motion(1.0, 0.0)));
    let late = scene.fly(&first);
    send((MOTION, motion(2.0, 0.0)));
    first.near.ask();
    let second = scene.open("b", true);
    advance(Duration::from_millis(600)).await;
    send(key(31, false));
    assert!(!first.near.alive(), "o canal calado fecha-se");
    let moved = scene.fly(&second);
    scene.land(&second, moved);
    scene.land(&first, late);
    send(key(32, true));
    let after = scene.fly(&second);
    scene.land(&second, after);
    let expected = [key(30, true), key(30, false), key(31, true), (MOTION, motion(1.0, 0.0)), (MOTION, motion(2.0, 0.0)), key(31, false), key(32, true)];
    assert_eq!(scene.gestures(), expected);
}

/// Um nó antigo não conta os gestos: o que pode ter chegado não se repete, só segue o que nem saiu.
#[tokio::test(start_paused = true)]
async fn an_old_node_never_gets_a_gesture_twice() {
    let scene = Scene::new();
    let first = scene.open("a", false);
    scene.sender.send(KEY, code(30, true));
    let arrived = scene.fly(&first);
    scene.land(&first, arrived);
    scene.sender.send(KEY, code(30, false));
    first.near.ask();
    let second = scene.open("b", false);
    advance(Duration::from_millis(600)).await;
    scene.sender.send(KEY, code(31, true));
    let moved = scene.fly(&second);
    assert!(moved.contains(&(HELD, codes([]))), "e o que está premido vai sempre");
    scene.land(&second, moved);
    assert_eq!(scene.gestures(), [key(30, true), key(30, false), key(31, true)]);
}

/// Um soluço com tudo confirmado muda o controle de canal, mas não obriga a ligar de novo.
#[tokio::test(start_paused = true)]
async fn a_hiccup_with_nothing_pending_keeps_the_link() {
    let scene = Scene::new();
    let first = scene.open("a", true);
    scene.sender.send(KEY, code(30, false));
    first.near.ask();
    let frames = scene.fly(&first);
    scene.land(&first, frames);
    first.near.ask();
    let second = scene.open("b", true);
    advance(Duration::from_millis(600)).await;
    scene.sender.send(KEY, code(31, false));
    assert!(second.near.queue.between(1 << 20, false).is_some() && first.near.alive());
}

/// Os de um nó antigo também só valem pelo canal do último HELD.
#[tokio::test]
async fn gestures_of_another_link_do_not_count() {
    let scene = Scene::new();
    let (first, second) = (scene.open("a", false), scene.open("b", false));
    for (pair, frame) in [(&first, (HELD, vec![])), (&first, key(30, true)), (&second, (HELD, codes([30]))), (&first, key(31, true)), (&second, key(30, false))]
    {
        scene.land(pair, vec![frame]);
    }
    assert_eq!(scene.gestures(), [key(30, true), key(30, false)]);
}

/// Sem canal durante muito tempo, um clique antigo já não se faz.
#[tokio::test(start_paused = true)]
async fn old_gestures_are_not_done_later() {
    for (pause, expected) in [(1, 2), (60, 1)] {
        let scene = Scene::new();
        let first = scene.open("a", true);
        scene.sender.send(KEY, code(30, false));
        first.near.close();
        assert!(!scene.sender.send(MOTION, motion(1.0, 1.0)));
        advance(Duration::from_secs(pause)).await;
        let second = scene.open("b", true);
        scene.sender.send(KEY, code(31, false));
        let frames = scene.fly(&second);
        scene.land(&second, frames);
        assert_eq!(scene.gestures().len(), expected);
    }
}
