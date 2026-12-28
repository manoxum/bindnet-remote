use std::sync::atomic::{AtomicU64, Ordering};

/// A chave do acordo do ensaio. O que se aprende de cada acordo (`wire::pacts`) é do processo
/// inteiro: com a mesma em todos, um ensaio fazia outro ver a ligação recusada.
pub(super) fn key() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! { static KEY: String = format!("{:064x}", NEXT.fetch_add(1, Ordering::Relaxed)); }
    KEY.with(String::clone)
}
