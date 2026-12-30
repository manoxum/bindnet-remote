//! A porta de transferência: um meio círculo ao meio da borda do lado do vizinho. Com um arrasto
//! (janela ou ficheiro), só o que entra nela passa; fora, a borda é a do sistema.
use super::Area;
use crate::wire::frames::Side;

/// Comprimento ao longo da borda; para dentro é metade.
pub const LONG: f64 = 240.0;

/// O ponto está dentro da porta desse lado do ecrã (o extremo do ecrã conta).
pub fn within(screen: Area, side: Side, x: f64, y: f64) -> bool {
    let (depth, along) = match side {
        Side::Left => (x - screen.x, y - screen.y - screen.height / 2.0),
        Side::Right => (screen.x + screen.width - x, y - screen.y - screen.height / 2.0),
        Side::Top => (y - screen.y, x - screen.x - screen.width / 2.0),
        Side::Bottom => (screen.y + screen.height - y, x - screen.x - screen.width / 2.0),
    };
    depth <= LONG / 2.0 && along.abs() <= LONG / 2.0
}

/// A borda não leva o rato? Só com o botão premido e um arrasto (janela ou ficheiros), fora da porta.
/// Um arrasto cujo fim nunca chegou não pode deixar a borda presa depois de o botão subir.
#[cfg(any(windows, test))]
pub fn holds_back(button_down: bool, window: bool, files: bool, inside: bool) -> bool {
    button_down && (window || files) && !inside
}

/// Uma faixa marcada como aberta só prende a borda enquanto o botão está premido.
#[cfg(any(windows, test))]
pub fn strip_holds(shown: u8, bit: u8, button_down: bool) -> Option<bool> {
    (shown != 0 && button_down).then_some(shown & bit != 0)
}

/// Passos (50 ms) que uma faixa de apanhar espera que um arrasto entre nela.
#[cfg(any(windows, test))]
pub const PATIENCE: u32 = 30;

/// A faixa que cobre a borda está debaixo do ponteiro: um arrasto de verdade entra logo. Sem entrar
/// nenhum, o «premido» era falso (rato vazio) ou não são ficheiros, e a faixa não pode prender o rato.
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
        assert_eq!(strip_holds(2, 2, true), Some(true));
        assert_eq!(strip_holds(2, 2, false), None, "a faixa que ninguém fechou");
    }

    #[test]
    fn a_strip_nobody_dragged_into_lets_the_rat_go() {
        assert!(!abandoned(true, false, PATIENCE - 1), "um arrasto ainda pode estar a chegar");
        assert!(abandoned(true, false, PATIENCE), "rato vazio com um botão dado como premido");
        assert!(!abandoned(true, true, PATIENCE * 100), "com o arrasto lá dentro espera-se por ele");
        assert!(!abandoned(false, false, PATIENCE * 100), "o cartão tem o seu próprio prazo");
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
