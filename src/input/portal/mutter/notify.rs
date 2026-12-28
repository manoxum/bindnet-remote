//! Os gestos, ditos diretamente ao Mutter.
use anyhow::{Context, Result};

use super::super::session::Gesture;
use super::desktop::Desktop;

impl Desktop {
    pub async fn send(&self, gesture: Gesture) -> Result<()> {
        let session = &self.session;
        match gesture {
            Gesture::Motion(dx, dy) => session.call::<_, _, ()>("NotifyPointerMotionRelative", &(dx, dy)).await?,
            Gesture::Button(code, down) => session.call("NotifyPointerButton", &(code, down)).await?,
            Gesture::Key(code, down) => session.call("NotifyKeyboardKeycode", &(code as u32, down)).await?,
            Gesture::Keysym(symbol, down) => session.call("NotifyKeyboardKeysym", &(symbol as u32, down)).await?,
            Gesture::Steps(axis, steps) => session.call("NotifyPointerAxisDiscrete", &(axis as u32, steps)).await?,
            Gesture::Scroll(dx, dy) => session.call("NotifyPointerAxis", &(dx, dy, 0u32)).await?,
            Gesture::Point(x, y) => {
                let stream = self.cast.as_ref().context("a partilha do ecrã não foi autorizada")?.stream.path().as_str();
                session.call("NotifyPointerMotionAbsolute", &(stream, x, y)).await?
            }
        }
        Ok(())
    }
}
