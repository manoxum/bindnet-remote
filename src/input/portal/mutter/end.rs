//! Como acaba uma sessão direta que o agente não pediu para fechar: ecrã bloqueado, «Parar» no
//! GNOME ou autorização retirada. Só com o ecrã bloqueado se reabre sozinho.
use std::fmt;

use futures_util::{StreamExt, stream::select_all};
use tokio::sync::watch;
use tokio::task::AbortHandle;
use zbus::Connection;
use zbus::proxy::SignalStream;
use zbus::zvariant::OwnedObjectPath;

use super::{desktop, inhibited, root, route};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Locked,
    Stopped,
    Revoked,
}

impl fmt::Display for End {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            End::Locked => "o ecrã está bloqueado",
            End::Stopped => "a partilha foi parada no GNOME. Para voltar, carregue em «Retomar», no programa Bindnet.",
            End::Revoked => "a autorização direta do GNOME foi retirada. Para o sistema perguntar, carregue em «Retomar», no programa Bindnet.",
        })
    }
}

impl End {
    /// O monitor extra volta por quem o vê, no outro computador: o «Retomar» daqui não o abre.
    pub fn of_monitor(self) -> &'static str {
        match self {
            End::Locked => "o ecrã está bloqueado",
            End::Stopped => "a partilha foi parada no GNOME",
            End::Revoked => "a autorização direta do GNOME foi retirada",
        }
    }
}

impl std::error::Error for End {}

/// Quem parou ou revogou não quer que volte sozinho.
pub fn by_choice(problem: &anyhow::Error) -> bool {
    matches!(problem.downcast_ref(), Some(End::Stopped | End::Revoked))
}

pub fn locked_out(problem: &anyhow::Error) -> bool {
    problem.downcast_ref() == Some(&End::Locked) || inhibited(problem)
}

fn classify(direct: bool, locked: bool) -> End {
    match (direct, locked) {
        (false, _) => End::Revoked,
        (true, true) => End::Locked,
        (true, false) => End::Stopped,
    }
}

pub async fn why() -> End {
    classify(route::direct(), locked().await)
}

/// Com o ecrã bloqueado o GNOME recusa sessões novas. Cria-se uma que não arranca, que nada
/// mostra nem usa e sai com a ligação.
pub async fn locked() -> bool {
    probe().await.is_err_and(|problem| inhibited(&problem))
}

async fn probe() -> anyhow::Result<()> {
    let bus = Connection::session().await?;
    let remote = root(&bus, desktop::SERVICE, "/org/gnome/Mutter/RemoteDesktop").await?;
    let _: OwnedObjectPath = remote.call("CreateSession", &()).await?;
    Ok(())
}

/// Vigia uma sessão pelos sinais `Closed` e pela autorização. Largado, deixa de vigiar.
pub struct Watch {
    end: watch::Receiver<Option<End>>,
    task: AbortHandle,
}

impl Watch {
    /// Os sinais têm de ser subscritos antes de a sessão arrancar.
    pub fn over(closed: Vec<SignalStream<'static>>) -> Watch {
        let (told, end) = watch::channel(None);
        let task = tokio::spawn(async move {
            let mut closed = select_all(closed);
            let how = tokio::select! {
                Some(_) = closed.next() => why().await,
                () = route::revoked() => End::Revoked,
            };
            told.send_replace(Some(how));
        })
        .abort_handle();
        Watch { end, task }
    }

    /// `None`: quem a abriu fechou-a primeiro.
    pub fn ending(&self) -> impl Future<Output = Option<End>> + Send + use<> {
        let mut end = self.end.clone();
        async move { end.wait_for(Option::is_some).await.ok().and_then(|how| *how) }
    }

    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // Os sinais seguram a ligação, e com ela a sessão.
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_locked_screen_reopens_by_itself() {
        assert_eq!(classify(false, true), End::Revoked);
        assert_eq!(classify(true, true), End::Locked);
        assert_eq!(classify(true, false), End::Stopped);
        assert!(by_choice(&End::Stopped.into()) && by_choice(&End::Revoked.into()) && !by_choice(&End::Locked.into()));
        assert!(locked_out(&End::Locked.into()) && locked_out(&anyhow::anyhow!("Session creation inhibited")));
        assert!(!locked_out(&End::Stopped.into()));
    }
}
