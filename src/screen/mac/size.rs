/// A imagem a enviar: a largura pedida, sem aumentar o ecrã, com lados pares.
pub fn fit(wanted: u32, (width, height): (f64, f64)) -> (u32, u32) {
    let wide = f64::from(wanted.clamp(320, 3840)).min(width);
    ((wide as u32) & !1, ((wide * height / width).round() as u32) & !1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_shape_of_the_screen() {
        assert_eq!(fit(1920, (2880.0, 1800.0)), (1920, 1200));
        assert_eq!(fit(3840, (1440.0, 900.0)), (1440, 900));
        assert_eq!(fit(1, (2560.0, 1440.0)), (320, 180));
        assert_eq!(fit(1000, (1080.0, 1920.0)), (1000, 1778));
    }
}
