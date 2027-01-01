//! A porta de transferência: um meio círculo ao meio da borda do lado do vizinho. Com um arrasto
//! (janela ou ficheiro), só o que entra nela passa; fora, a borda é a do sistema.
use super::Area;
use crate::wire::frames::Side;

#[cfg(any(windows, test))]
pub mod life;

/// Comprimento ao longo da borda; para dentro é metade.
pub const LONG: f64 = 240.0;

/// O ponto está dentro da porta desse lado do ecrã (o extremo do ecrã conta).
pub fn within(screen: Area, side: Side, x: f64, y: f64) -> bool {
    within_by(screen, side, (x, y), 0.0)
}

/// O mesmo, com uma folga à volta da porta.
pub fn within_by(screen: Area, side: Side, (x, y): (f64, f64), slack: f64) -> bool {
    let (depth, along) = match side {
        Side::Left => (x - screen.x, y - screen.y - screen.height / 2.0),
        Side::Right => (screen.x + screen.width - x, y - screen.y - screen.height / 2.0),
        Side::Top => (y - screen.y, x - screen.x - screen.width / 2.0),
        Side::Bottom => (screen.y + screen.height - y, x - screen.x - screen.width / 2.0),
    };
    depth <= LONG / 2.0 + slack && along.abs() <= LONG / 2.0 + slack
}

/// O retângulo (esquerda, topo, direita, fundo) que a porta desse lado ocupa: é onde se apanha.
#[cfg(any(windows, test))]
pub fn rect(screen: Area, side: Side) -> [i32; 4] {
    let (long, deep) = (LONG as i32, (LONG / 2.0) as i32);
    let [left, top] = [screen.x as i32, screen.y as i32];
    let [right, bottom] = [left + screen.width as i32, top + screen.height as i32];
    let along = |from: i32, to: i32| (from + to - long) / 2;
    match side {
        Side::Left => [left, along(top, bottom), left + deep, along(top, bottom) + long],
        Side::Right => [right - deep, along(top, bottom), right, along(top, bottom) + long],
        Side::Top => [along(left, right), top, along(left, right) + long, top + deep],
        Side::Bottom => [along(left, right), bottom - deep, along(left, right) + long, bottom],
    }
}

/// No último píxel desse lado: já não é passar perto, é empurrar para o outro computador.
#[cfg(any(windows, test))]
pub fn at_edge(screen: Area, side: Side, x: f64, y: f64) -> bool {
    match side {
        Side::Left => x <= screen.x,
        Side::Right => x >= screen.x + screen.width - 1.0,
        Side::Top => y <= screen.y,
        Side::Bottom => y >= screen.y + screen.height - 1.0,
    }
}

/// A borda não leva o rato? Só com o botão premido e um arrasto (janela ou ficheiros), fora da porta.
/// Um arrasto cujo fim nunca chegou não pode deixar a borda presa depois de o botão subir.
#[cfg(any(windows, test))]
pub fn holds_back(button_down: bool, window: bool, files: bool, inside: bool) -> bool {
    button_down && (window || files) && !inside
}

/// Passos (50 ms) que uma faixa de apanhar espera que um arrasto entre nela.
#[cfg(any(windows, test))]
pub const PATIENCE: u32 = 30;

/// A faixa aberta por empurrão está debaixo do ponteiro: um arrasto de verdade entra logo. Sem
/// entrar nenhum, o «premido» era falso (rato vazio) ou não são ficheiros, e não pode prender o rato.
/// A zona da porta não tem prazo: vive com o círculo (ver `life`).
#[cfg(any(windows, test))]
pub fn abandoned(take: bool, entered: bool, ticks: u32) -> bool {
    take && !entered && ticks >= PATIENCE
}

/// Uma barreira de borda (x1, y1, x2, y2) encurtada ao vão da porta.
#[cfg(any(target_os = "linux", test))]
pub fn clip((x1, y1, x2, y2): (i32, i32, i32, i32), side: Side) -> (i32, i32, i32, i32) {
    let cut = |from: i32, to: i32| {
        let (middle, half) = ((from + to + 1) / 2, LONG as i32 / 2);
        ((middle - half).max(from), (middle + half - 1).min(to))
    };
    if side.vertical() {
        let (y1, y2) = cut(y1, y2);
        (x1, y1, x2, y2)
    } else {
        let (x1, x2) = cut(x1, x2);
        (x1, y1, x2, y2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_keeps_the_border_once_the_button_is_up() {
        assert!(holds_back(true, true, false, false) && holds_back(true, false, true, false));
        assert!(!holds_back(true, true, false, true), "na porta passa");
        assert!(!holds_back(false, true, true, false), "um arrasto cujo fim nunca chegou");
        assert!(!holds_back(true, false, false, false), "o botão premido sem arrasto visto");
    }

    #[test]
    fn a_strip_nobody_dragged_into_lets_the_rat_go() {
        assert!(!abandoned(true, false, PATIENCE - 1), "um arrasto ainda pode estar a chegar");
        assert!(abandoned(true, false, PATIENCE), "rato vazio com um botão dado como premido");
        assert!(!abandoned(true, true, PATIENCE * 100), "com o arrasto lá dentro espera-se por ele");
        assert!(!abandoned(false, false, PATIENCE * 100), "o cartão tem o seu próprio prazo");
    }

    #[test]
    fn what_catches_is_what_is_seen() {
        let screen = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let [left, top, right, bottom] = rect(screen, side);
            assert!(within(screen, side, left.into(), top.into()) && within(screen, side, f64::from(right - 1), f64::from(bottom - 1)));
            assert!((right - left) * (bottom - top) == 240 * 120, "não tapa o resto do ecrã");
        }
        assert!(at_edge(screen, Side::Right, 1919.0, 540.0) && !at_edge(screen, Side::Right, 1905.0, 540.0));
    }

    #[test]
    fn only_the_middle_of_the_border_is_the_door() {
        let screen = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
        assert!(within(screen, Side::Right, 1919.0, 540.0) && within(screen, Side::Right, 1805.0, 425.0));
        assert!(!within(screen, Side::Right, 1919.0, 80.0), "o canto é do sistema");
        assert!(!within(screen, Side::Right, 1700.0, 540.0), "longe da borda");
        assert!(within(screen, Side::Top, 960.0, 0.0) && !within(screen, Side::Top, 100.0, 0.0));
        assert_eq!(clip((1920, 0, 1920, 1079), Side::Right), (1920, 420, 1920, 659));
        assert_eq!(clip((0, 0, 99, 0), Side::Top), (0, 0, 99, 0), "um ecrã mais curto do que a porta");
    }
}
