//! Contas puras sobre a janela que a extensão descreve: como a recortar da captura e onde cai um
//! ponto do visor no ecrã principal.
use serde::Deserialize;

const ONLY_THIS_NODE: &str = "stream-properties=props,node.dont-fallback=(string)true,node.dont-reconnect=(string)true";

/// Retângulos em píxeis lógicos: x, y, largura, altura.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct View {
    pub id: u64,
    pub title: String,
    /// O ícone da aplicação (`Gio.Icon` em texto); uma extensão antiga não o diz.
    #[serde(default)]
    pub icon: String,
    pub frame: [i32; 4],
    /// A moldura com as sombras: é o canto dela que fica no canto da captura.
    pub buffer: [i32; 4],
    pub screen: [i32; 4],
    pub scale: f64,
    /// As teclas vão para ela.
    pub focused: bool,
    /// Está à frente: os cliques dentro dela chegam-lhe.
    pub top: bool,
}

impl View {
    fn scaled(&self, side: i32) -> u32 {
        (f64::from(side.max(0)) * self.scale.max(1.0)).round() as u32
    }

    /// Tamanho da imagem, em píxeis.
    pub fn size(&self) -> (u32, u32) {
        (self.scaled(self.frame[2]), self.scaled(self.frame[3]))
    }

    /// A linha do GStreamer: o fluxo da janela tem o tamanho do ecrã (`canvas`), com a janela no
    /// canto de cima; recorta-se a moldura. `None`: a janela não cabe no que o sistema entrega.
    pub fn element(&self, node: u32, (width, height): (u32, u32)) -> Option<String> {
        let (left, top) = (self.scaled(self.frame[0] - self.buffer[0]), self.scaled(self.frame[1] - self.buffer[1]));
        let (wide, high) = self.size();
        let right = width.checked_sub(left + wide)?;
        let bottom = height.checked_sub(top + high)?;
        (wide > 0 && high > 0).then(|| {
            format!(
                "pipewiresrc path={node} {ONLY_THIS_NODE} do-timestamp=true keepalive-time=500 \
                 ! videocrop left={left} top={top} right={right} bottom={bottom}"
            )
        })
    }

    /// De 0 a 1 na janela para 0 a 1 no ecrã principal. `None`: fora dele.
    pub fn on_screen(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let along = |part: f64, from: i32, size: i32, screen: i32, room: i32| {
            let at = f64::from(from - screen) + part.clamp(0.0, 1.0) * f64::from((size - 1).max(0));
            (room > 0 && (0.0..f64::from(room)).contains(&at)).then(|| at / f64::from(room))
        };
        Some((along(x, self.frame[0], self.frame[2], self.screen[0], self.screen[2])?, along(y, self.frame[1], self.frame[3], self.screen[1], self.screen[3])?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View { frame: [100, 50, 400, 300], buffer: [90, 42, 420, 320], screen: [0, 0, 1280, 720], scale: 1.0, ..View::default() }
    }

    #[test]
    fn only_the_frame_is_cut_out_of_the_stream() {
        let line = view().element(7, (1280, 720)).unwrap();
        assert!(line.starts_with("pipewiresrc path=7 ") && line.ends_with("videocrop left=10 top=8 right=870 bottom=412"), "{line}");
        assert_eq!(view().element(7, (300, 720)), None);
    }

    #[test]
    fn a_point_stays_inside_the_window() {
        assert_eq!(view().on_screen(0.0, 0.0), Some((100.0 / 1280.0, 50.0 / 720.0)));
        assert_eq!(view().on_screen(9.0, 9.0), Some((499.0 / 1280.0, 349.0 / 720.0)));
        assert_eq!(View { frame: [1300, 0, 10, 10], ..view() }.on_screen(0.0, 0.0), None);
    }
}
