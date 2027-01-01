//! Onde a imagem fica no monitor, e a que ponto dela corresponde um ponto da janela.

/// Onde a imagem fica dentro do monitor, inteira e sem deformar: esquerda, cima, largura e altura.
pub fn fit(image: (u32, u32), room: (u32, u32)) -> [i32; 4] {
    let (image, room) = ((f64::from(image.0.max(1)), f64::from(image.1.max(1))), (f64::from(room.0), f64::from(room.1)));
    let scale = (room.0 / image.0).min(room.1 / image.1);
    let (wide, tall) = ((image.0 * scale).round(), (image.1 * scale).round());
    [((room.0 - wide) / 2.0) as i32, ((room.1 - tall) / 2.0) as i32, wide as i32, tall as i32]
}

/// Um ponto da janela na imagem, de 0 a 65535 em cada eixo; fora dela fica na margem.
pub fn place(at: (i32, i32), image: (u32, u32), room: (u32, u32)) -> Option<[u16; 2]> {
    if image.0 == 0 || image.1 == 0 || room.0 == 0 || room.1 == 0 {
        return None;
    }
    let [left, top, width, height] = fit(image, room);
    let part = |value: i32, size: i32| (f64::from(value) / f64::from(size.max(1)) * 65535.0).round().clamp(0.0, 65535.0) as u16;
    Some([part(at.0 - left, width), part(at.1 - top, height)])
}
