//! Cada cópia nova chega ao outro sem borda nem foco: só por se copiar.
use super::pictures::png;
use super::*;
use crate::clipboard::image::{COPIED_IMAGE, PASTED_IMAGES};
use crate::clipboard::{PASTED, SECRET};

async fn copied(on: &Computer) {
    let _ = on.events.send(Event::ClipboardChanged);
    sleep(Duration::from_millis(900)).await;
}

fn texts() -> Vec<String> {
    PASTED.with_borrow(Vec::clone)
}

#[tokio::test]
async fn a_text_reaches_the_other_both_ways_and_does_not_echo() {
    let tree = Tree::new("partilha-texto");
    let (a, b) = ready(&tree.0, ("send", "receive")).await;
    COPIED.set("um".into());
    copied(&a).await;
    assert_eq!(texts(), ["um"]);
    // O sistema de `b` anuncia o que lá se escreveu: não volta.
    copied(&b).await;
    assert_eq!(texts(), ["um"]);
    COPIED.set("dois".into());
    copied(&b).await;
    assert_eq!(texts(), ["um", "dois"], "de quem só é controlado também chega");
    COPIED.set("um".into());
    copied(&b).await;
    assert_eq!(texts(), ["um", "dois", "um"], "copiado outra vez, depois de outra coisa");
}

#[tokio::test]
async fn a_picture_and_files_reach_it_too() {
    let tree = Tree::new("partilha-resto");
    let (a, b) = ready(&tree.0, ("send", "receive")).await;
    COPIED_IMAGE.set(png(640, 480));
    copied(&b).await;
    assert_eq!(PASTED_IMAGES.with_borrow(Vec::len), 1);
    copied(&a).await;
    assert_eq!(PASTED_IMAGES.with_borrow(Vec::len), 1, "não volta");
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    copied(&b).await;
    let done = pasted().await.expect("chegaram");
    assert_eq!(std::fs::read(done[0].join("grande")).unwrap(), big());
}

#[tokio::test]
async fn what_must_not_leave_stays() {
    let tree = Tree::new("partilha-nao");
    let (mut a, b) = ready(&tree.0, ("send", "receive")).await;
    COPIED.set("senha".into());
    SECRET.set(true);
    copied(&a).await;
    SECRET.set(false);
    assert!(texts().is_empty(), "marcada por um gestor de senhas");
    a.change(|node| node.clipboard = false);
    settle().await;
    (copied(&a).await, copied(&b).await);
    assert!(texts().is_empty(), "desligada de um lado não sai nem entra");
}

#[tokio::test]
async fn who_only_watches_neither_gets_nor_sends() {
    let tree = Tree::new("partilha-ver");
    let (a, mut b) = ready(&tree.0, ("send", "receive")).await;
    b.change(|node| node.view_only = true);
    settle().await;
    COPIED.set("só ver".into());
    (copied(&a).await, copied(&b).await);
    assert!(texts().is_empty());
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = a.events.send(Event::Look(Box::new(move |hub| drop(tell.send(hub.peers[ID].clip.text.clone())))));
    assert_eq!(told.await.unwrap(), "", "nem saiu de quem está a ver");
}

#[tokio::test]
async fn big_files_wait_for_the_border() {
    let tree = Tree::new("partilha-grande");
    let (a, _b) = ready(&tree.0, ("send", "receive")).await;
    let big = tree.0.join("enorme");
    std::fs::File::create(&big).unwrap().set_len(33 << 20).unwrap();
    COPIED_FILES.set(vec![big]);
    copied(&a).await;
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 0);
    assert!(!store::base(&tree.0).exists());
}

/// Copiar em `a`, colar em `b`, copiar lá e voltar: um pedido que `b` não respondeu não gasta a cópia nova.
#[tokio::test]
async fn going_back_and_forth_loses_nothing() {
    let tree = Tree::new("partilha-vaivem");
    let (a, b) = ready(&tree.0, ("send", "receive")).await;
    COPIED.set("um".into());
    copied(&a).await;
    cross(&a);
    a.input(Input::Motion(-400.0, 0.0));
    settle().await;
    COPIED.set("dois".into());
    copied(&a).await;
    cross(&a);
    settle().await;
    COPIED.set("três".into());
    copied(&b).await;
    assert_eq!(texts().last().unwrap(), "três", "{:?}", texts());
}

#[tokio::test]
async fn the_same_files_go_again_after_something_else_came() {
    let tree = Tree::new("partilha-repete");
    let (a, b) = ready(&tree.0, ("send", "receive")).await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    copied(&a).await;
    COPIED_FILES.set(vec![]);
    COPIED.set("outra coisa".into());
    copied(&b).await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    copied(&a).await;
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 2);
}
