//! Regras puras do arrasto: se é mesmo mover a janela (e não mudar-lhe o tamanho) e a que bordas
//! do ecrã chegou o cursor quando a largaram.
use crate::input::edge::Area;
use crate::wire::frames::Side;

/// Largura da moldura onde se pega para mudar o tamanho.
const GRIP: f64 = 8.0;
/// Em cima a barra de título começa logo: a pega é mais fina.
const TOP_GRIP: f64 = 4.0;
/// Distância à borda do ecrã que ainda conta como lá ter chegado.
const REACH: f64 = 2.0;

/// Começou a mover-se pela barra de título (ou pelo teclado), e não pela moldura.
pub fn is_move((x, y): (f64, f64), window: Area) -> bool {
    let (right, bottom) = (window.x + window.width, window.y + window.height);
    let around = x >= window.x - GRIP && x <= right + GRIP && y >= window.y - TOP_GRIP && y <= bottom + GRIP;
    let gripped = x - window.x <= GRIP || right - x <= GRIP || y - window.y <= TOP_GRIP || bottom - y <= GRIP;
    !(around && gripped)
}

/// Os lados do ecrã encostados ao cursor.
pub fn touching((x, y): (f64, f64), screen: Area) -> impl Iterator<Item = Side> {
    let near = [
        (Side::Left, x - screen.x),
        (Side::Right, screen.x + screen.width - 1.0 - x),
        (Side::Top, y - screen.y),
        (Side::Bottom, screen.y + screen.height - 1.0 - y),
    ];
    near.into_iter().filter(|(_, away)| *away <= REACH).map(|(side, _)| side)
}

/// Para o registo: onde estava o cursor, e em que ecrã, quando a janela foi largada.
pub fn whereabouts((x, y): (f64, f64), screen: Area) -> String {
    format!("cursor {x:.0},{y:.0}; ecrã {:.0}x{:.0} em {:.0},{:.0}", screen.width, screen.height, screen.x, screen.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Area = Area { x: 100.0, y: 100.0, width: 400.0, height: 300.0 };

    #[test]
    fn the_frame_resizes_and_the_title_moves() {
        assert!(is_move((300.0, 115.0), WINDOW));
        for grip in [(101.0, 250.0), (499.0, 250.0), (503.0, 250.0), (300.0, 399.0), (300.0, 101.0), (499.0, 399.0)] {
            assert!(!is_move(grip, WINDOW), "{grip:?}");
        }
    }

    #[test]
    fn says_which_borders_were_reached() {
        let screen = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
        assert_eq!(touching((1919.0, 500.0), screen).collect::<Vec<_>>(), [Side::Right]);
        assert_eq!(touching((0.0, 1079.0), screen).collect::<Vec<_>>(), [Side::Left, Side::Bottom]);
        assert_eq!(touching((900.0, 500.0), screen).count(), 0);
    }
}
