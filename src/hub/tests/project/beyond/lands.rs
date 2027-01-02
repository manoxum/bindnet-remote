//! Onde o ficheiro fica, conforme o sítio onde se largou.
use super::*;

#[tokio::test]
async fn the_file_follows_the_mouse_to_the_next_computer_and_lands_where_it_points() {
    for push_first in [false, true] {
        let dir = tree(&format!("fora-vizinho-{push_first}"));
        GHOSTS.with_borrow_mut(Vec::clear);
        let (a, shown, neighbour) = within(&dir).await;
        pointed(&dir);
        pull(&a, &dir);
        settle().await;
        if push_first {
            push(&a);
            settle().await;
            assert_eq!(target(&a).await, None, "sem o nó dizer que são ficheiros, o rato fica");
        }
        caught(&shown);
        settle().await;
        assert_eq!(ghosts(), (1, 0), "segue o ponteiro daqui");
        push(&a);
        sleep(Duration::from_millis(400)).await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()));
        assert_eq!(ghosts(), (1, 1), "e depois no vizinho");
        assert!(nothing_sent(&dir), "nada sai antes de se largar");
        a.input(Input::Button(272, false));
        assert!(arrives(dir.join("apontada/nota.txt")).await);
        assert!(!at(&dir, "a").exists() && !at(&dir, "vizinho").exists());
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test]
async fn carried_on_to_a_monitor_here_it_lands_here() {
    let dir = tree("fora-casa");
    let (a, shown, neighbour) = within(&dir).await;
    pointed(&dir);
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    settle().await;
    push(&a);
    sleep(Duration::from_millis(400)).await;
    // Atravessa o vizinho e chega ao portátil.
    a.input(Input::Motion(-2000.0, 0.0));
    sleep(Duration::from_millis(400)).await;
    assert_eq!(ghosts(), (2, 1));
    land();
    assert!(arrives(dir.join("apontada/nota.txt")).await);
    assert!(clean(&[&a, &shown, &neighbour]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn in_monitors_side_by_side_it_lands_where_the_mouse_really_is() {
    // O rato passa sem ninguém o dizer: nenhuma borda é empurrada.
    let dir = tree("fora-encostado");
    let (a, shown, neighbour) = within(&dir).await;
    pointed(&dir);
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    sleep(Duration::from_millis(400)).await;
    button(&a, false);
    land();
    assert!(arrives(dir.join("apontada/nota.txt")).await);
    assert!(!at(&dir, "vizinho").exists(), "não vai para o vizinho da grelha");
    assert!(clean(&[&a, &shown, &neighbour]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dropped_on_the_door_it_goes_to_the_next_computer_as_before() {
    for before_the_answer in [false, true] {
        let dir = tree(&format!("fora-porta-{before_the_answer}"));
        let (a, shown, neighbour) = within(&dir).await;
        over_the_window();
        pull(&a, &dir);
        settle().await;
        if before_the_answer {
            button(&a, false);
            settle().await;
            look(&shown, |hub| hub.caught(ID.into(), DROPPED.with_borrow(Clone::clone))).await;
        } else {
            caught(&shown);
            sleep(Duration::from_millis(400)).await;
            button(&a, false);
            land();
        }
        assert!(arrives(at(&dir, "vizinho")).await);
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}
