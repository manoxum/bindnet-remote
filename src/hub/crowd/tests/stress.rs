//! Gestos ao acaso de várias pessoas: aconteça o que acontecer, nada fica premido no sistema.
use std::collections::BTreeSet;
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::crowd::arbiter::Arbiter;
use crate::input::Act::{self, Button, Key, Motion, Point, Scroll};

const PEOPLE: [&str; 3] = ["a", "b", "old"];
const CODES: [u16; 4] = [29, 30, 272, 273];

/// xorshift: o mesmo número dá sempre o mesmo ensaio.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

fn press(code: u16, down: bool) -> Act {
    if code >= 256 { Button(code, down) } else { Key(code, down) }
}

/// O que o sistema tem premido, depois de cada passo.
fn apply(table: &mut Arbiter, system: &mut BTreeSet<u16>) {
    for act in table.done.drain(..) {
        if let Key(code, down) | Button(code, down) = act {
            if down {
                system.insert(code)
            } else {
                system.remove(&code)
            };
        }
    }
    table.refused.clear();
    let owned: BTreeSet<u16> = table.guests.values().flat_map(|guest| guest.pressed.iter().copied()).collect();
    assert_eq!(*system, owned, "o que está premido é sempre de alguém");
}

#[test]
fn nothing_is_ever_left_pressed() {
    for seed in 1..=400 {
        let (mut dice, mut table, mut system, mut now) = (Dice(seed), Arbiter::default(), BTreeSet::new(), Instant::now());
        let mut down = [const { BTreeSet::<u16>::new() }; 3];
        for _ in 0..600 {
            let who = dice.roll(3) as usize;
            let act = match dice.roll(12) {
                0..=5 => {
                    let code = CODES[dice.roll(4) as usize];
                    let pressing = down[who].insert(code) || !down[who].remove(&code);
                    Some(press(code, pressing))
                }
                6 | 7 => Some(Point(dice.roll(100) as f64 / 100.0, 0.5)),
                8 => Some(Motion(1.0, 1.0)),
                9 => Some(Scroll(0, 120)),
                10 if dice.roll(6) == 0 => {
                    table.leave(PEOPLE[who]);
                    down[who].clear();
                    None
                }
                11 if dice.roll(6) == 0 => {
                    table.person(now);
                    None
                }
                _ => None,
            };
            if let Some(act) = act {
                table.act(PEOPLE[who], who != 2, act, now);
            }
            apply(&mut table, &mut system);
            now += Duration::from_millis([0, 5, 30, 400, 12_000, 31_000][(dice.roll(30) as usize).min(5 + dice.roll(25) as usize) % 6]);
            table.tick(now);
            apply(&mut table, &mut system);
        }
        // Todos largam o que têm nas mãos, sem ninguém sair.
        for (who, held) in down.iter_mut().enumerate() {
            for code in std::mem::take(held) {
                table.act(PEOPLE[who], who != 2, press(code, false), now);
                apply(&mut table, &mut system);
            }
        }
        for _ in 0..300 {
            now += Duration::from_millis(10);
            table.tick(now);
            apply(&mut table, &mut system);
        }
        assert!(system.is_empty(), "ensaio {seed}: ficou premido {system:?}");
    }
}

#[test]
fn a_full_queue_still_lets_go() {
    let (mut table, now) = (Arbiter::default(), Instant::now());
    table.act("a", true, Button(272, true), now);
    table.act("b", true, Button(272, true), now);
    for _ in 0..2000 {
        table.act("b", true, Scroll(0, 1), now);
    }
    table.act("b", true, Button(272, false), now);
    table.act("a", true, Button(272, false), now);
    table.done.clear();
    table.tick(now + Duration::from_millis(500));
    assert_eq!(table.done.iter().filter(|act| **act == Button(272, false)).count(), 1);
    assert!(table.guests["b"].pressed.is_empty());
}
