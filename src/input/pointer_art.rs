//! O cursor do Bindnet, desenhado em código: seta no verde do tema com contorno branco.

/// ARGB.
const FILL: u32 = 0xFF1F_BF87;
const EDGE: u32 = 0xFFFF_FFFF;
/// Os cantos da seta numa grelha de 32; o primeiro é o ponto que clica.
const ARROW: [(f32, f32); 7] = [(2.0, 2.0), (2.0, 24.0), (8.0, 18.0), (12.0, 28.0), (17.0, 26.0), (13.0, 17.0), (21.0, 17.0)];
const OUTLINE: f32 = 1.6;

/// `size` x `size` píxeis, de cima para baixo, e a posição do ponto que clica.
pub fn arrow(size: u32) -> (Vec<u32>, u32) {
    let scale = size as f32 / 32.0;
    let pixel = |at: u32| {
        let point = ((at % size) as f32 / scale + 0.5 / scale, (at / size) as f32 / scale + 0.5 / scale);
        let edges = || (0..ARROW.len()).map(|i| (ARROW[i], ARROW[(i + 1) % ARROW.len()]));
        let crossings = edges().filter(|(a, b)| (a.1 > point.1) != (b.1 > point.1) && point.0 < (b.0 - a.0) * (point.1 - a.1) / (b.1 - a.1) + a.0);
        let inside = crossings.count() % 2 == 1;
        let near = edges().any(|(a, b)| distance(point, a, b) <= OUTLINE);
        match (inside, near) {
            (_, true) => EDGE,
            (true, false) => FILL,
            _ => 0,
        }
    };
    ((0..size * size).map(pixel).collect(), (ARROW[0].0 * scale) as u32)
}

fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.0 - a.0 - along * dx).hypot(p.1 - a.1 - along * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_green_arrow_outlined_in_white_on_nothing() {
        for size in [32, 48] {
            let (pixels, hot) = arrow(size);
            let at = |x: u32, y: u32| pixels[(y * size + x) as usize];
            assert_eq!(at(hot, hot), EDGE);
            assert_eq!(at(size * 6 / 32, size * 14 / 32), FILL);
            assert_eq!(at(size - 1, 0), 0);
        }
    }
}
