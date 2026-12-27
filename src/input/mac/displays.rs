//! Os monitores deste Mac, em pontos: é nessa medida que o cursor se move.
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsBuiltin, CGDisplayMode, CGDisplayModelNumber, CGDisplaySerialNumber, CGError,
    CGGetActiveDisplayList, CGMainDisplayID,
};

use super::rules::names::{Panel, names};
use crate::input::edge::Area;
use crate::wire::messages::Monitor;

const MOST: usize = 16;

fn ids() -> Vec<CGDirectDisplayID> {
    let (mut ids, mut count) = ([0; MOST], 0);
    // SAFETY: há lugar para `MOST` números, e o sistema diz quantos escreveu.
    let result = unsafe { CGGetActiveDisplayList(MOST as u32, ids.as_mut_ptr(), &mut count) };
    if result == CGError::Success { ids[..(count as usize).min(MOST)].to_vec() } else { vec![] }
}

fn area(id: CGDirectDisplayID) -> Area {
    let bounds = CGDisplayBounds(id);
    Area { x: bounds.origin.x, y: bounds.origin.y, width: bounds.size.width, height: bounds.size.height }
}

pub fn areas() -> Vec<Area> {
    ids().into_iter().map(area).collect()
}

/// O ecrã com a barra de menus: é o que se mostra.
pub fn main() -> (CGDirectDisplayID, Area) {
    let id = CGMainDisplayID();
    (id, area(id))
}

/// Tamanho da imagem do ecrã, em píxeis: num Retina são mais do que os pontos.
pub fn pixels(id: CGDirectDisplayID) -> (f64, f64) {
    let mode = CGDisplayCopyDisplayMode(id);
    let (width, height) = (CGDisplayMode::pixel_width(mode.as_deref()), CGDisplayMode::pixel_height(mode.as_deref()));
    let Area { width: points, height: tall, .. } = area(id);
    // Rodado, o modo continua a descrever o ecrã deitado.
    match (width.max(height) as f64, width.min(height) as f64) {
        (0.0, _) | (_, 0.0) => (points, tall),
        (long, short) if points >= tall => (long, short),
        (long, short) => (short, long),
    }
}

pub async fn screen_size() -> Option<(u32, u32)> {
    let all = Area::around(areas())?;
    Some((all.width as u32, all.height as u32))
}

/// Pela ordem do sistema, que é a que `Act::EnterScreen` usa.
pub async fn monitors() -> Vec<Monitor> {
    let (ids, main) = (ids(), CGMainDisplayID());
    let panels: Vec<Panel> =
        ids.iter().map(|&id| Panel { builtin: CGDisplayIsBuiltin(id), model: CGDisplayModelNumber(id), serial: CGDisplaySerialNumber(id) }).collect();
    let described = ids.iter().zip(names(&panels)).map(|(&id, name)| {
        let Area { x, y, width, height } = area(id);
        Monitor { name, x: x as i32, y: y as i32, width: width as u32, height: height as u32, primary: id == main }
    });
    described.collect()
}
