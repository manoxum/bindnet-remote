//! RFCOMM no canal fixo 22. Quem se liga tem ainda de passar o aperto de mão do acordo.
//! Publicado no BlueZ como serviço, para o Android o encontrar sem emparelhar.
use std::time::Duration;

use tokio::net::UnixStream;

use super::{Connected, claim, listener::Secrets};
use crate::link::Medium;
use crate::wire::conn;

mod profile;
mod socket;

pub use socket::dial;
use socket::{listen, stream};

const CHANNEL: u8 = 22;
/// Canal e serviço que o app Android procura (ver BluetoothWire.kt).
pub type Service = (u8, &'static str);
pub const CONTROL: Service = (CHANNEL, profile::SERVICE);
pub const SERVICES: Service = (23, "b17d0e7a-6c1f-4a6e-9a57-2b9f5a1c8534");
const RETRY: Duration = Duration::from_secs(20);

pub fn medium() -> Medium {
    Medium { kind: "bluetooth", name: "Bluetooth".into() }
}

/// Atende enquanto houver Bluetooth; volta a tentar se for ligado depois.
pub async fn serve((channel, service): Service, secrets: Secrets, connected: impl Fn(Connected) + Clone + Send + 'static) {
    let (accepted, mut incoming) = tokio::sync::mpsc::channel(4);
    let published = profile::publish(accepted.clone(), channel, service).await;
    // Sem o BlueZ a publicar, atende-se o canal à mão: serve entre computadores.
    let _bus = match published {
        Ok(bus) => Some(bus),
        Err(problem) => {
            eprintln!("Bluetooth sem serviço publicado (o celular não o encontra): {problem}");
            std::thread::spawn(move || {
                while !accepted.is_closed() {
                    let _ = listen(&accepted);
                    std::thread::sleep(RETRY);
                }
            });
            None
        }
    };
    while let Some((fd, remote)) = incoming.recv().await {
        let (secrets, connected) = (secrets.clone(), connected.clone());
        tokio::spawn(async move {
            eprintln!("Bluetooth: ligação recebida de {remote}");
            let Ok(stream) = stream(fd) else { return };
            let find = |id: &[u8; 16]| secrets.lock().unwrap().iter().find(|secret| secret.id == *id).cloned();
            match accept(stream, find, remote.clone()).await {
                Ok(link) => {
                    eprintln!("Bluetooth: canal aberto com {remote}");
                    connected(link);
                }
                Err(problem) => eprintln!("Bluetooth: aperto de mão recusado a {remote}: {problem:#}"),
            }
        });
    }
}

async fn accept(stream: UnixStream, find: impl Fn(&[u8; 16]) -> Option<conn::Secret>, remote: String) -> anyhow::Result<Connected> {
    let (reader, writer, node, said) = conn::accept(Box::new(stream), find).await?;
    let medium = claim::settle(said, medium())?;
    let reader = conn::confirmed(reader).await?;
    Ok(Connected { node, reader, writer, medium, path: "bluetooth".into(), remote, dialed: false, ends: None, flows: None })
}

/// Endereço do adaptador; vazio sem Bluetooth. Vale mesmo desligado: lê-se só no arranque
/// e quem o ligar depois tem de poder usar o canal.
pub async fn own_address() -> String {
    async fn read() -> ashpd::zbus::Result<String> {
        let bus = ashpd::zbus::Connection::system().await?;
        let adapter = ashpd::zbus::Proxy::new(&bus, "org.bluez", "/org/bluez/hci0", "org.bluez.Adapter1").await?;
        adapter.get_property("Address").await
    }
    read().await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// Fala com o BlueZ deste computador, num canal e serviço só do ensaio:
    /// cargo test bluez -- --ignored
    #[tokio::test]
    #[ignore = "precisa de Bluetooth ligado"]
    async fn bluez_publishes_the_service() {
        let (accepted, _incoming) = tokio::sync::mpsc::channel(1);
        let _connection = super::profile::publish(accepted, 27, "b17d0e7a-6c1f-4a6e-9a57-2b9f5a1c85ff").await.unwrap();
    }
}
