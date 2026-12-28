//! Distinguir um canal que caiu de uma rede que não leva tanto.
use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::link::{Link, Session, Set};

fn same(a: &Option<Arc<Link>>, b: &Option<Arc<Link>>) -> bool {
    a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
}

/// A fila encheu porque o canal caiu, e não por falta de débito? Espera por saber.
pub(super) async fn lost(links: &Set, session: Session, link: Option<Arc<Link>>) -> bool {
    while same(&links.of(session), &link) {
        if !link.as_ref().is_some_and(|link| link.silent()) {
            return false;
        }
        sleep(Duration::from_millis(20)).await;
    }
    true
}
