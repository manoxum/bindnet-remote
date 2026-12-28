//! Via direta do compositor do GNOME (Mutter): o mesmo que os portais fazem, sem o GNOME voltar
//! a perguntar. Só com a autorização dada na instalação (ver `route`). É uma API privada do
//! Mutter: se falhar, quem chama volta aos portais.
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

pub mod capture;
mod cast;
pub mod desktop;
mod end;
mod grabber;
mod notify;
pub mod route;

pub use cast::Cast;
pub use end::{End, Watch, by_choice, locked, locked_out};

async fn proxy(bus: &Connection, service: &'static str, path: OwnedObjectPath, interface: &'static str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, service, path, interface).await
}

async fn root(bus: &Connection, service: &'static str, path: &'static str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, service, path, service).await
}

/// Com o ecrã bloqueado o GNOME não abre sessões: é esperar, não pedir pelos portais.
pub fn inhibited(problem: &anyhow::Error) -> bool {
    format!("{problem:#}").contains("Session creation inhibited")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_screen_is_not_a_reason_to_ask_again() {
        assert!(inhibited(&anyhow::anyhow!("org.freedesktop.DBus.Error.AccessDenied: Session creation inhibited")));
        assert!(!inhibited(&anyhow::anyhow!("org.freedesktop.DBus.Error.UnknownMethod")));
    }
}
