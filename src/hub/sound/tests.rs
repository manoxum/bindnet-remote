use super::*;

#[test]
fn only_a_new_turn_changes_the_output_in_use() {
    let choice = |enabled, turn| SoundGroup { enabled, turn, ..SoundGroup::default() };
    let mut sound = Sound::default();
    sound.choose(choice(true, 5));
    assert_eq!(sound.turn, None);
    sound.choose(SoundGroup { outputs: vec!["x".into()], ..choice(true, 5) });
    assert_eq!(sound.turn, None);
    sound.choose(choice(false, 6));
    assert_eq!(sound.turn, Some(false));
}

#[test]
fn remembers_the_output_used_before() {
    let mut sound = Sound::default();
    for current in ["alsa", group::NAME, ""] {
        sound.found(Found { current: current.into(), ..Found::default() });
    }
    assert_eq!(sound.before, "alsa");
    assert!(sound.reaches("n1"));
    sound.choose(SoundGroup { nodes: vec!["n2".into()], ..SoundGroup::default() });
    assert!(!sound.reaches("n1") && sound.reaches("n2"));
}
