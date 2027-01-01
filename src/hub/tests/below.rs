//! Um nó por baixo do segundo monitor: entra-se e sai-se só pela borda que os une.
use super::*;
use crate::input::edge::borders::Borders;
use crate::wire::messages::Monitor;

#[tokio::test(start_paused = true)]
async fn a_node_below_the_second_screen_is_left_only_by_the_top() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.change(|node| (node.x, node.y) = (1, 1));
    let monitor = |name: &str, x, primary| Monitor { name: name.into(), x, width: 2000, height: 1000, primary, ..Monitor::default() };
    let _ = a.events.send(Event::Monitors(vec![monitor("eDP-1", 0, true), monitor("HDMI-1", 2000, false)]));
    settle().await;
    let main = Area { x: 0.0, y: 0.0, width: 2000.0, height: 1000.0 };
    let borders = Borders { sides: vec![Side::Bottom], dead: vec![(main, Side::Bottom)], through: vec![] };
    assert_eq!(a.grabbed().last(), Some(&Grab::Edges(borders)));

    // Por baixo do principal não há nada: fica-se aqui.
    a.input(Input::Activated { side: Side::Bottom, x: 1000.0, y: 1000.0 });
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some(_))]));
    assert!(b.did().is_empty());

    a.input(Input::Activated { side: Side::Bottom, x: 3000.0, y: 1000.0 });
    for (dx, dy) in [(-5000.0, 0.0), (0.0, 5000.0), (5000.0, 0.0)] {
        a.input(Input::Motion(dx, dy));
    }
    settle().await;
    assert!(matches!(b.did()[..], [Act::Enter(Side::Top, _), ..]));
    assert_eq!(a.grabbed(), [], "saiu por um lado sem ecrã");
    // Por cima volta-se ao HDMI-1.
    a.input(Input::Motion(0.0, -5000.0));
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((x, _)))] if x >= 2000.0));
}

#[tokio::test(start_paused = true)]
async fn a_change_of_dead_borders_waits_for_the_mouse_to_come_back() {
    let (mut a, _b) = pair(("send", "receive")).await;
    a.change(|node| (node.x, node.y) = (1, 1));
    let monitors = |width| {
        let monitor = |name: &str, x, width, primary| Monitor { name: name.into(), x, width, height: 1000, primary, ..Monitor::default() };
        Event::Monitors(vec![monitor("eDP-1", 0, width, true), monitor("HDMI-1", 2000, 2000, false)])
    };
    let _ = a.events.send(monitors(2000));
    a.input(Input::Activated { side: Side::Bottom, x: 3000.0, y: 1000.0 });
    settle().await;
    a.grabbed();
    // Refazer a captura agora largava o rato a meio do controle.
    let _ = a.events.send(monitors(1900));
    settle().await;
    assert_eq!(a.grabbed(), []);
    a.input(Input::Motion(0.0, -5000.0));
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some(_)), Grab::Edges(_)]));
}
