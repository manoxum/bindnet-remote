use super::*;

#[tokio::test(start_paused = true)]
async fn our_own_gestures_are_not_the_person() {
    let presence = Presence::default();
    let start = Instant::now();
    presence.begin().await;
    assert_eq!(presence.after_ours(start), None, "a meio de um gesto não se sabe");
    presence.end();
    sleep(Duration::from_millis(50)).await;
    assert_eq!(presence.after_ours(start - SLACK), None);
    assert!(presence.after_ours(Instant::now()).is_some_and(|after| after > SURE));
    // Na dúvida, o gesto seguinte espera e a pausa não se repete.
    presence.pause(Instant::now() + PAUSE);
    let asked = Instant::now();
    presence.begin().await;
    assert_eq!(asked.elapsed(), PAUSE);
    presence.end();
    presence.begin().await;
    assert_eq!(asked.elapsed(), PAUSE);
}

#[cfg(target_os = "linux")]
#[tokio::test(start_paused = true)]
async fn the_repeat_of_a_held_key_is_not_the_person() {
    let presence = Presence::default();
    presence.begin().await;
    presence.note(&Act::Key(30, true));
    presence.end();
    sleep(Duration::from_secs(5)).await;
    assert_eq!(presence.after_ours(Instant::now()), None);
    // O Shift premido não repete: a pessoa continua a contar.
    presence.note(&Act::Key(30, false));
    presence.note(&Act::Key(42, true));
    assert!(presence.after_ours(Instant::now()).is_some());
}
