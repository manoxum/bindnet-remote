//! O que não passa: interruptor desligado, só ver, nó antigo, sem pedido e acordo revogado.
use super::*;
use crate::clipboard::files::UNREADABLE;

async fn nothing_arrives(dir: &Path) {
    sleep(Duration::from_millis(400)).await;
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 0);
    assert!(!store::base(dir).exists(), "nada se gravou");
}

#[tokio::test]
async fn the_switch_off_on_either_side_stops_it() {
    let tree = Tree::new("desligado");
    let (a, mut b) = ready(&tree.0, ("send", "receive")).await;
    b.change(|node| node.clipboard_files = false);
    settle().await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    cross(&a);
    nothing_arrives(&tree.0).await;
}

#[tokio::test]
async fn an_old_node_gets_nothing_new() {
    let tree = Tree::new("antigo");
    let (a, _b) = ready(&tree.0, ("send", "receive")).await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.copies_files = false)));
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    cross(&a);
    nothing_arrives(&tree.0).await;
}

/// Oferece a lista diretamente ao recetor de `b`, como faria um nó que não respeita as regras.
async fn offered(b: &Computer, batch: u32, entry: u32, size: u64) -> bool {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = b.events.send(Event::Look(Box::new(move |hub| {
        let notice = FileNotice { id: 1, size, clip: Some(Clip { batch, entry, dropped: false, carried: false, image: false }), ..FileNotice::default() };
        let _ = tell.send(hub.peers[ID].clip.inbound.open(&notice).is_ok());
    })));
    told.await.unwrap()
}

#[tokio::test]
async fn only_who_may_is_heard_and_revoking_ends_it() {
    let tree = Tree::new("quem");
    // `b` não se deixa controlar por `a`, nem lhe pediu nada.
    let (_a, watched) = ready(&tree.0, ("send", "")).await;
    assert!(!offered(&watched, 1, 0, 100).await);

    let (_a, mut b) = ready(&tree.0, ("send", "receive")).await;
    assert!(!offered(&b, 1, 1, 10).await, "um ficheiro sem lista");
    assert!(!offered(&b, 1, 0, u64::MAX).await, "uma lista sem limite");
    assert!(offered(&b, 1, 0, 100).await);
    b.change(|node| node.clipboard_files = false);
    settle().await;
    assert!(!offered(&b, 1, 1, 10).await && !offered(&b, 2, 0, 100).await);
}

/// Largar na borda é um gesto de quem controla: a um pedido nosso não se responde com um.
#[tokio::test]
async fn a_drop_is_only_taken_from_who_controls_this_computer() {
    let tree = Tree::new("largar");
    let (_a, watched) = ready(&tree.0, ("send", "")).await;
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = watched.events.send(Event::Look(Box::new(move |hub| {
        let inbound = &hub.peers[ID].clip.inbound;
        inbound.ask();
        let notice =
            FileNotice { id: 1, size: 100, clip: Some(Clip { batch: 1, entry: 0, dropped: true, carried: false, image: false }), ..FileNotice::default() };
        let _ = tell.send(inbound.open(&notice).is_ok());
    })));
    assert!(!told.await.unwrap());
}

#[tokio::test]
async fn a_cancelled_file_takes_the_batch_with_it() {
    let tree = Tree::new("meio");
    let (_a, b) = ready(&tree.0, ("send", "receive")).await;
    let _ = b.events.send(Event::Look(Box::new(|hub| {
        let inbound = &hub.peers[ID].clip.inbound;
        let open = |entry, size| {
            inbound.open(&FileNotice {
                id: 1,
                size,
                clip: Some(Clip { batch: 1, entry, dropped: false, carried: false, image: false }),
                ..FileNotice::default()
            })
        };
        let list = br#"[{"path":"a","size":8}]"#;
        let mut target = open(0, list.len() as u64).unwrap();
        target.write_at(list, 0).unwrap();
        target.finish().unwrap();
        let mut file = open(1, 8).unwrap();
        file.write_at(b"meio", 0).unwrap();
        drop(file);
        assert!(open(1, 8).is_err(), "o lote acabou");
    })));
    nothing_arrives_in(&tree.0.join("remote-clipboard").join(ID)).await;
}

/// A pasta do nó pode ficar, mas sem lotes.
async fn nothing_arrives_in(node: &Path) {
    sleep(Duration::from_millis(200)).await;
    assert_eq!(std::fs::read_dir(node).map_or(0, |all| all.count()), 0);
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 0);
}

#[tokio::test]
async fn without_knowing_what_was_copied_nothing_is_replaced() {
    let tree = Tree::new("ilegivel");
    let (a, _b) = ready(&tree.0, ("send", "receive")).await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    UNREADABLE.set(true);
    // `b` não consegue ler o que tem copiado; `a` não chega a ler nada e não envia.
    cross(&a);
    nothing_arrives(&tree.0).await;
    UNREADABLE.set(false);
}

#[tokio::test]
async fn files_have_their_own_permission() {
    let tree = Tree::new("texto");
    let (mut a, mut b) = ready(&tree.0, ("send", "receive")).await;
    // Só o texto ligado, de qualquer dos lados, não deixa passar ficheiros.
    for from in [0, 1] {
        COPIED_FILES.set(vec![tree.0.join("copiar")]);
        if from == 0 {
            a.change(|node| node.clipboard_files = false)
        } else {
            b.change(|node| node.clipboard_files = false)
        }
        settle().await;
        cross(&a);
        nothing_arrives(&tree.0).await;
        if from == 0 {
            a.change(|node| node.clipboard_files = true)
        } else {
            b.change(|node| node.clipboard_files = true)
        }
        settle().await;
    }
}
