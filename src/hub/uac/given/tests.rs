use super::*;

const ALL: Grant = Grant { view: true, far: true, unlock: true, stopped: true };

#[test]
fn each_part_takes_only_its_own() {
    let left = |part: Part| part.without(ALL);
    assert_eq!(left(Part::View), Grant { view: false, far: false, ..ALL });
    assert_eq!(left(Part::Unlock), Grant { unlock: false, stopped: false, ..ALL });
    assert_eq!(left(Part::All), Grant::default());
}

#[test]
fn what_was_taken_counts_before_the_service_does_it() {
    let mut barred = Barred::default();
    barred.add(Part::Unlock);
    assert_eq!(barred.apply(ALL), (Grant { view: true, far: true, ..Grant::default() }, vec![Part::Unlock]));
    barred.add(Part::All);
    assert_eq!(barred.apply(ALL).0, Grant::default());
    assert!(barred.apply(Grant::default()).1.is_empty(), "já saiu de lá: não há mais que pedir");
}

#[test]
fn the_panel_reads_the_way_in() {
    let given = |view, far, unlock| Given::from(Grant { view, far, unlock, stopped: false });
    assert_eq!(given(false, false, true), Given { uac: "no", pin: true });
    assert_eq!((given(true, false, false).uac, given(true, true, false).uac), ("local", "internet"));
}
