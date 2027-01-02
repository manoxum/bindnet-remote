//! O que não chega a sair, e o rato que fica livre depois.
use super::*;

#[tokio::test]
async fn back_inside_escape_or_a_node_that_gives_up_send_nothing() {
    for way in 0..3 {
        let dir = tree(&format!("fora-desiste-{way}"));
        let (a, shown, neighbour) = within(&dir).await;
        over_the_window();
        pull(&a, &dir);
        settle().await;
        caught(&shown);
        settle().await;
        if way == 0 {
            // De volta ao meio da janela.
            sleep(Duration::from_millis(300)).await;
            point(&a, 30000);
            button(&a, false);
            settle().await;
            land();
        } else {
            push(&a);
            sleep(Duration::from_millis(400)).await;
            if way == 1 {
                a.input(Input::Key(crate::input::keys::ESCAPE, true));
            } else {
                look(&shown, |hub| hub.drop_offer(true)).await;
                settle().await;
            }
            settle().await;
            assert!(look(&neighbour, |hub| !hub.carrying_anything()).await, "a referência sai do vizinho");
            a.input(Input::Button(272, false));
        }
        sleep(Duration::from_millis(300)).await;
        assert!(nothing_sent(&dir));
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test]
async fn a_node_cannot_put_a_reference_here_without_a_drag_of_this_mouse() {
    let dir = tree("fora-mentira");
    let (a, shown, _neighbour) = within(&dir).await;
    TAKES.set(true);
    point(&a, 300);
    settle().await;
    let path = dir.join("enviar/nota.txt");
    look(&shown, move |hub| hub.caught(ID.into(), vec![path])).await;
    sleep(Duration::from_millis(200)).await;
    assert_eq!(ghosts(), (0, 0));
    assert!(clean(&[&a, &shown]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn to_a_version_that_does_not_carry_it_the_door_still_only_takes_drops() {
    let dir = tree("fora-antiga");
    let (a, shown, _neighbour) = within(&dir).await;
    look(&shown, |hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.takes_out = false).await;
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    settle().await;
    assert!(clean(&[&a, &shown]).await, "não o apanha: larga-se na porta, como antes");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn after_dropping_it_elsewhere_the_mouse_leaves_by_the_same_door() {
    for through_the_door in [true, false] {
        let dir = tree(&format!("fora-solto-{through_the_door}"));
        let (a, shown, _neighbour) = within(&dir).await;
        pointed(&dir);
        pull(&a, &dir);
        if !through_the_door {
            // Sai pela borda, mas longe da porta.
            mouse(&a, crate::wire::frames::POINTER, [300u16.to_be_bytes(), 3000u16.to_be_bytes()].concat());
        }
        settle().await;
        if through_the_door {
            caught(&shown);
            settle().await;
        }
        a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
        settle().await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()));
        // O largar fica do outro lado: a janela nunca o vê.
        a.input(Input::Button(272, false));
        settle().await;
        a.input(Input::Motion(5000.0, 0.0));
        settle().await;
        assert_eq!(target(&a).await, None);
        point(&a, 300);
        settle().await;
        a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
        settle().await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()), "sem botão nenhum, o rato sai");
        let _ = std::fs::remove_dir_all(dir);
    }
}
