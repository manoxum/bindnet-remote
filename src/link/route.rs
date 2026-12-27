use std::sync::Arc;

use super::Link;

/// Por onde vai o próximo bloco de dados. `shared`: o canal também leva o controle e tem de
/// ficar folgado.
#[derive(Clone)]
pub struct Route {
    pub link: Arc<Link>,
    pub shared: bool,
}

/// Todos os canais que respondem e não são do meio `taken`, ou o melhor deles partilhado. O
/// Bluetooth, lento, e o gateway, que gasta internet, só entram quando não há mais nenhum.
pub fn spare(sorted: Vec<Arc<Link>>, taken: Option<&str>) -> Vec<Route> {
    // O canal por UDP é da imagem e dos gestos: os blocos vão pelo TCP ao lado, se o houver.
    let beside = |link: &Arc<Link>| link.udp && sorted.iter().any(|tcp| !tcp.udp && !tcp.stale() && tcp.medium == link.medium);
    let sorted: Vec<_> = sorted.iter().filter(|link| !beside(link)).cloned().collect();
    let answering = sorted.iter().any(|link| !link.stale());
    let last = |link: &Arc<Link>| ["bluetooth", "gateway"].contains(&link.medium.kind);
    let last_only = sorted.iter().all(|link| link.stale() || last(link));
    let usable: Vec<_> = sorted.into_iter().filter(|link| (!link.stale() || !answering) && (last_only || !last(link))).collect();
    let shared = |link: &Arc<Link>| taken == Some(&*link.medium.name);
    if usable.iter().any(|link| !shared(link)) {
        return usable.into_iter().filter(|link| !shared(link)).map(|link| Route { link, shared: false }).collect();
    }
    usable.into_iter().take(1).map(|link| Route { link, shared: true }).collect()
}
