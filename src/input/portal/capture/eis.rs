//! Os eventos captados chegam pelo EIS, venha a captura dos portais ou direta do GNOME.
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

use anyhow::{Context, Result};
use reis::ei::{self, button::ButtonState, keyboard::KeyState};
use reis::event::{DeviceCapability, EiEvent};
use reis::tokio::EiConvertEventStream;
use tokio::sync::mpsc::UnboundedSender;

use super::super::super::Input;

pub struct Events {
    pub context: ei::Context,
    _connection: reis::event::Connection,
    pub stream: EiConvertEventStream,
}

pub async fn connect(socket: OwnedFd) -> Result<Events> {
    let context = ei::Context::new(UnixStream::from(socket))?;
    let (connection, stream) = context.handshake_tokio("Bindnet", ei::handshake::ContextType::Receiver).await.ok().context("o sistema não deu os eventos")?;
    Ok(Events { context, _connection: connection, stream })
}

/// Trata um evento do fluxo; falha quando o sistema o fecha.
pub fn take(context: &ei::Context, event: Option<Result<EiEvent, reis::Error>>, inputs: &UnboundedSender<Input>) -> Result<()> {
    match event {
        Some(Ok(EiEvent::SeatAdded(seat))) => {
            seat.seat.bind_capabilities(DeviceCapability::Pointer | DeviceCapability::Keyboard | DeviceCapability::Scroll | DeviceCapability::Button);
            context.flush()?;
        }
        Some(Ok(EiEvent::Disconnected(_))) | Some(Err(_)) | None => anyhow::bail!("o sistema fechou a captura"),
        Some(Ok(event)) => {
            if let Some(input) = translate(event) {
                let _ = inputs.send(input);
            }
        }
    }
    Ok(())
}

fn translate(event: EiEvent) -> Option<Input> {
    Some(match event {
        EiEvent::PointerMotion(motion) => Input::Motion(motion.dx, motion.dy),
        EiEvent::Button(button) => Input::Button(button.button as u16, button.state == ButtonState::Press),
        EiEvent::KeyboardKey(key) => Input::Key(key.key as u16, key.state == KeyState::Press),
        EiEvent::ScrollDiscrete(scroll) => Input::Scroll(scroll.discrete_dx, scroll.discrete_dy),
        // Um passo de roda são cerca de 15 píxeis de deslocamento contínuo.
        EiEvent::ScrollDelta(scroll) => Input::Scroll((scroll.dx * 8.0) as i32, (scroll.dy * 8.0) as i32),
        _ => return None,
    })
}
