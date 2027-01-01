use super::*;

#[test]
fn the_extra_monitor_does_not_undo_the_grid() {
    let names = [vec!["eDP-1".to_string()], vec!["HDMI-1".to_string()], vec!["Meta-0".to_string()]];
    let screens = [(0, 0, 1920, 1080), (1920, 0, 800, 600), (2720, 0, 640, 360)];
    let cells = serde_json::from_str(r#"{"eDP-1":{"x":0,"y":0},"HDMI-1":{"x":0,"y":-1}}"#).unwrap();
    assert_eq!(physical(&names, &screens, &cells), [(0, 600, 1920, 1080), (0, 0, 800, 600), (2720, 0, 640, 360)]);
    assert_eq!(physical(&names, &screens, &Cells::default()), screens);
}

#[test]
fn follows_the_grid() {
    let screens = [(0, 0, 1920, 1080), (1920, 0, 800, 600)];
    assert_eq!(positions(&screens, &[Some((0, 0)), Some((-1, 0))], &[]), Some(vec![(800, 0), (0, 0)]));
    assert_eq!(positions(&screens, &[Some((0, 0)), Some((0, -1))], &[]), Some(vec![(0, 600), (0, 0)]));
    assert_eq!(positions(&screens, &[Some((0, 0)), Some((1, -1))], &[]), Some(vec![(0, 450), (1920, 0)]));
    assert_eq!(positions(&screens, &[None, None], &[]), None);
}

#[test]
fn a_node_between_two_monitors_keeps_them_apart() {
    let screens = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
    let at = |cell, nodes: &[(i64, i64)]| positions(&screens, &[Some((0, 0)), Some(cell)], nodes).unwrap()[1];
    // este (0) | nó (1) | HDMI (2): nenhuma das duas bordas a captar encosta a outro monitor.
    assert_eq!(at((2, 0), &[(1, 0)]), (1919, 1080));
    assert_eq!(at((2, 0), &[]), (1920, 0), "só um buraco: ficam lado a lado");
    assert_eq!(at((2, 0), &[(3, 0), (1, 1)]), (1920, 0), "o nó não está no meio");
    assert_eq!(at((0, 2), &[(0, 1)]), (1920, 1079));
    // O terceiro está por baixo do primeiro, onde o segundo ia parar: antes encostados do que sobrepostos.
    let three = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080), (0, 1080, 2560, 1440)];
    let cells = [Some((0, 0)), Some((2, 0)), Some((0, 1))];
    assert_eq!(positions(&three, &cells, &[(1, 0)]), positions(&three, &cells, &[]));
    assert_eq!(positions(&screens, &[Some((0, 0)), Some((-2, 0))], &[(-1, 0)]), Some(vec![(1919, 0), (0, 1080)]));
}
