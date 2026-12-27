use std::time::Duration;

use ashpd::zbus::Connection;

/// O GNOME diz há quanto tempo ninguém mexe no computador; os outros ambientes não.
#[derive(Default)]
pub struct Idle(Option<Connection>);

impl Idle {
    pub async fn read(&mut self) -> Option<Duration> {
        const NAME: &str = "org.gnome.Mutter.IdleMonitor";
        if self.0.is_none() {
            self.0 = Connection::session().await.ok();
        }
        let reply = self.0.as_ref()?.call_method(Some(NAME), "/org/gnome/Mutter/IdleMonitor/Core", Some(NAME), "GetIdletime", &()).await.ok()?;
        reply.body().deserialize().ok().map(Duration::from_millis)
    }
}
