use super::*;

#[test]
fn only_what_the_helper_did_not_inject_is_local() {
    let mut local = Local::default();
    local.see(Some(900));
    local.see(None);
    assert!(!local.touched, "ainda não se está a ver");
    local.since = Some(1000);
    local.see(Some(1000));
    local.own(2000);
    local.see(Some(2000 + SLACK));
    assert!(!local.touched, "é o que se injetou");
    assert!(local.see(Some(2001 + SLACK)), "diz-se quando fica preso");
    assert!(!local.see(Some(5000)), "e só uma vez");
    assert!(local.touched);
    local.own(9000);
    local.see(Some(9000));
    assert!(local.touched, "até o pedido fechar");
}

#[test]
fn the_clock_wraps_and_doubt_is_local() {
    let mut local = Local { since: Some(u32::MAX - 5), ..Local::default() };
    local.see(Some(u32::MAX - 6));
    assert!(!local.touched);
    local.own(u32::MAX - 5);
    local.see(Some(10));
    assert!(!local.touched, "a folga passa a volta do relógio");
    local.see(Some(60));
    assert!(local.touched);
    let mut local = Local { since: Some(5), ..Local::default() };
    local.see(None);
    assert!(local.touched);
}

#[test]
fn who_was_there_just_before_still_counts() {
    let seen = |injected, last| {
        let mut local = Local { injected, touched: true, ..Local::default() };
        local.restart(50_000);
        local.see(Some(last))
    };
    assert!(seen(None, 48_000), "parou há dois segundos");
    assert!(!seen(None, 40_000) && !seen(None, 9000), "já foi há muito");
    assert!(!seen(Some(42_000), 42_000 + SLACK), "foi o PIN anterior");
    assert!(seen(Some(42_000), 43_000), "depois do PIN anterior, alguém");
    assert!(seen(Some(9000), 45_000));
}

/// Só lê; o estado do processo não se mexe.
#[test]
fn windows_says_when_the_last_input_was() {
    assert!(last().is_some());
}
