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

/// Só há placa «Bindnet» no Linux.
#[cfg(target_os = "linux")]
#[test]
fn plays_here_only_while_nobody_else_can() {
    let output = |id: &str| Output { id: id.into(), name: id.into() };
    let mut sound = Sound::default();
    sound.found(Found { outputs: vec![output("hdmi"), output("alsa")], current: "alsa".into() });
    assert_eq!(sound.unheard(), None, "a placa «Bindnet» não está em uso");
    sound.found(Found { outputs: vec![output("hdmi"), output("alsa")], current: group::NAME.into() });
    assert_eq!(sound.unheard().as_deref(), Some("alsa"));
    sound.found(Found { outputs: vec![output("hdmi")], current: group::NAME.into() });
    assert_eq!(sound.unheard().as_deref(), Some("hdmi"), "a de antes foi desligada");
    sound.choose(SoundGroup { outputs: vec!["hdmi".into()], ..SoundGroup::default() });
    assert_eq!(sound.unheard(), None, "já toca na saída escolhida");
}

#[cfg(target_os = "linux")]
#[test]
fn has_no_output_only_without_a_real_one() {
    let mut sound = Sound::default();
    assert!(sound.deaf());
    for (id, deaf) in [("auto_null", true), ("alsa", false)] {
        sound.found(Found { outputs: vec![Output { id: id.into(), name: id.into() }], current: id.into() });
        assert_eq!(sound.deaf(), deaf);
    }
}
