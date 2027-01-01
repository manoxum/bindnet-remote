use super::*;

fn screen(x: f64) -> Area {
    Area { x, y: 0.0, width: 100.0, height: 50.0 }
}

fn fence(areas: Vec<Area>) -> Fence {
    Fence { areas, main: Some(screen(0.0)), at: None }
}

#[test]
fn a_guest_stays_on_the_screens_it_may_use() {
    assert_eq!(fence(vec![]).motion((500.0, 0.0)), (500.0, 0.0), "sem cerca");
    let mut one = fence(vec![screen(0.0)]);
    // Entrou pela direita do conjunto, onde está um monitor que mostra outro nó.
    one.at = Some(one.landing(Area { x: 0.0, y: 0.0, width: 200.0, height: 50.0 }, Side::Right, 0.2));
    assert_eq!(one.at, Some((97.0, 10.0)));
    assert_eq!(one.motion((30.0, 5.0)), (2.0, 5.0));
    assert_eq!(one.motion((-10.0, 0.0)), (-10.0, 0.0));
    one.areas.push(screen(100.0));
    assert_eq!(one.motion((60.0, 0.0)), (60.0, 0.0), "de um permitido para outro");
}

#[test]
fn a_position_nobody_knows_never_stops_the_mouse() {
    let mut one = fence(vec![screen(0.0)]);
    assert_eq!(one.motion((30.0, 0.0)), (30.0, 0.0), "ainda não entrou");
    one.at = Some((99.0, 10.0));
    // Alguém cá mexeu: a borda em que se julgava estar já não conta.
    one.at = None;
    assert_eq!(one.motion((30.0, 0.0)), (30.0, 0.0));
    // Uma posição absoluta volta a dizê-lo.
    assert_eq!(one.point((0.5, 0.5)), (0.5, 0.5));
    assert_eq!(one.motion((60.0, 0.0)), (49.0, 0.0));
}
