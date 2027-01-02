//! A doca sem abrir janelas: o que diz, onde põe cada coisa e como se vê.
use std::time::Instant;

use super::ask::Ask;
use super::ask::tests::{armed, picture};
use super::base::opens;
use super::dock::motion::Shown;
use super::draw::orb;
use super::layout::{Plan, plan};
use super::scene::{self, Press, Scene};
use super::wall::{Say, Wall};
use crate::wire::pane::Pane;

pub fn all() -> Vec<(&'static str, Scene)> {
    let name = "Portátil da Oficina";
    let mut asked = Wall::new(name);
    (asked.say, asked.refusable, asked.ready) = (Say::Asked, true, true);
    let now = Instant::now();
    let mut seen = Ask::default();
    seen.take(picture(1, (456, 376)), now);
    seen.painted(1, now);
    let (shown, ready) = (seen.scene(name, now), armed(now).scene(name, now));
    seen.arm();
    let mut large = Ask::default();
    large.take(picture(1, (912, 1400)), now);
    let failed = |pane| {
        let mut ask = Ask::default();
        ask.take(pane, now);
        ask.scene(name, now).unwrap()
    };
    let mut linking = asked.clone();
    (linking.say, linking.linkable) = (Say::Linking, false);
    let mut linkable = asked.clone();
    linkable.linkable = true;
    vec![
        ("permitir-daqui", scene::wall(&linkable)),
        ("permitir-pedido", scene::wall(&linking)),
        ("autorizar-outra-vez", {
            let mut ask = Ask::default();
            ask.linkable = true;
            ask.take(Pane::Identity, now);
            ask.scene(name, now).unwrap()
        }),
        ("nao-cabe", {
            let mut ask = armed(now);
            ask.fits(false);
            ask.scene(name, now).unwrap()
        }),
        ("nao-confirmado", failed(Pane::Identity)),
        ("sem-resposta", failed(Pane::Unknown)),
        ("pedido", shown.unwrap()),
        ("pedido-espera", seen.scene(name, now).unwrap()),
        ("pedido-pronto", ready.unwrap()),
        ("pedido-grande", large.scene(name, now).unwrap()),
        ("comandos", scene::deck(name, "Rede local · 12 ms · 3 pessoas", true)),
        ("contagem", scene::countdown(299)),
        ("uac", scene::wall(&asked)),
        ("bloqueio", scene::wall(&Wall::new(name))),
        ("sem-imagem", scene::late()),
        ("parada", scene::stopped()),
        ("volta", scene::back(name)),
        ("sair", scene::exit()),
        ("aviso", scene::told("O acordo de controle não inclui ver o ecrã.")),
    ]
}

/// Cada letra com metade do tamanho dela de largura.
fn rough(dots: i32) -> impl Fn(&str, (i32, i32)) -> i32 {
    move |text, (size, _)| text.chars().count() as i32 * size * dots / 192
}

#[test]
fn nothing_leaves_the_dock_or_covers_something_else() {
    for (width, dots) in [(1280, 96), (1920, 96), (1920, 144), (3840, 192), (1080, 96)] {
        for (name, scene) in all() {
            let Plan { height, orb, clock, title, note, buttons, picture, proof } = plan(&scene, (width, 1080), dots, rough(dots));
            let orb = [orb[0], orb[1], orb[0] + orb[2], orb[1] + orb[2]];
            let mut parts = vec![orb, title, note];
            parts.extend(scene.clock.map(|_| clock));
            parts.extend(&buttons);
            parts.extend(scene.ask.iter().flat_map(|_| [picture, proof]));
            assert!(height <= 620 * dots / 96, "{name}: fica projeção à vista");
            for (at, one) in parts.iter().enumerate() {
                assert!(one[0] >= 0 && one[1] >= 0 && one[2] <= width && one[3] <= height, "{name} {width}x{dots}: {one:?}");
                let over = |other: &[i32; 4]| one[0] < other[2] && other[0] < one[2] && one[1] < other[3] && other[1] < one[3];
                assert!(!parts[at + 1..].iter().any(over), "{name} {width}x{dots}: {parts:?}");
            }
            assert_eq!(buttons.len(), scene.buttons.len());
        }
    }
}

/// Só quando daqui se pode pedir: um botão que não fizesse nada não pode aparecer.
#[test]
fn linking_is_offered_only_when_it_can_be_asked() {
    let offers = |scene: &Scene| scene.buttons.iter().any(|button| button.press == Press::Link);
    for linkable in [false, true] {
        let (mut wall, mut ask) = (Wall::new("X"), Ask::default());
        (wall.linkable, ask.linkable) = (linkable, linkable);
        ask.take(Pane::Identity, Instant::now());
        assert_eq!([offers(&scene::wall(&wall)), offers(&ask.scene("X", Instant::now()).unwrap())], [linkable; 2]);
    }
}

#[test]
fn a_press_survives_the_trip_to_the_window() {
    for (_, scene) in all() {
        for button in scene.buttons {
            assert_eq!(Press::of(button.press as usize), Some(button.press));
        }
    }
    assert_eq!(Press::of(0), None);
}

#[test]
fn it_rises_from_the_base_of_its_own_monitor_and_goes_when_the_mouse_leaves() {
    let scene = scene::deck("nó", "", true);
    let plan = plan(&scene, (1920, 1080), 96, rough(96));
    let tall = plan.height;
    let mut shown = Shown { scene, plan, dots: 96, hover: None, tall: 0, wanted: tall, away: 0, since: Instant::now(), calm: false, told: 0 };
    let area = (100, 50, 1920, 1080);
    let (base, out) = ((1060, 1129), (1060, 400));
    for _ in 0..20 {
        let step = shown.step(area, base);
        assert!(step.place[1] + step.place[3] == 1130 && !step.leaves);
    }
    assert_eq!(shown.tall, tall);
    assert_eq!((0..40).filter(|_| shown.step(area, out).leaves).count(), 1, "diz-se uma só vez");
    shown.wanted = 0;
    (0..20).for_each(|_| drop(shown.step(area, out)));
    assert_eq!(shown.tall, 0);
}

#[test]
fn only_the_middle_of_the_last_line_opens_the_commands() {
    let size = (1920, 1080);
    assert!(opens((960, 1079), size) && opens((870, 1079), size) && opens((1050, 1079), size));
    assert!(!opens((860, 1079), size) && !opens((1060, 1079), size), "é da barra de tarefas do outro");
    assert!(!opens((960, 1078), size));
}

#[test]
fn the_orb_only_moves_while_no_image_comes() {
    for (name, scene) in all() {
        let plan = plan(&scene, (1920, 1080), 96, rough(96));
        let shown = Shown { scene, plan, dots: 96, hover: None, tall: 0, wanted: 0, away: 0, since: Instant::now(), calm: false, told: 0 };
        assert_eq!(shown.moves(), ["sem-imagem", "parada", "pedido-espera"].contains(&name), "{name}");
    }
}

/// O fio que o desenha é o que leva o rato ao outro computador: o orbe maior não o pode prender.
#[test]
#[ignore = "é uma medida: corre-se com --release"]
fn the_largest_orb_is_quick() {
    let mood = orb::Mood { ring: None, tone: scene::Tone::Plain, still: false, badge: true, seconds: 1.0 };
    let from = Instant::now();
    (0..50).for_each(|_| drop(std::hint::black_box(orb::draw(256, &mood))));
    println!("orbe de 256: {:.2} ms", from.elapsed().as_secs_f64() * 20.0);
}
