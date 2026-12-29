//! O computador visitado tranca: o outro fica sem o rato até ele autorizar.
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;
use crate::ipc::SessionRule;

fn rule(authorized_at: u64) -> Option<SessionRule> {
    Some(SessionRule { resume_minutes: 2, reask_hours: 0, authorized_at })
}

#[tokio::test(start_paused = true)]
async fn a_locked_computer_ignores_gestures_until_it_authorizes() {
    let (a, mut b) = pair(("send", "receive")).await;
    b.change(|node| node.session = rule(0));
    settle().await;
    b.did();
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(30, true));
    settle().await;
    assert_eq!(b.did(), []);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    b.change(|node| node.session = rule(now));
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(30, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(30, true)));
}
