//! A resposta de `c` depois do prazo: confirma-se o que `a` cola. `a` corre num fio à parte, para
//! ter a sua própria área de transferência.
use super::*;
use crate::clipboard::PASTED;
use crate::hub::clipboard::chain::PATIENCE;

/// `a` sozinho no seu fio, com os relógios e a área de transferência dele.
fn apart(node: Node, store: PathBuf) -> Computer {
    let (ready, made) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            let a = Computer::new(node, 2000.0).await;
            stores_in(&a, store);
            ready.send(a).unwrap();
            std::future::pending::<()>().await;
        });
    });
    made.recv().unwrap()
}

/// `a` separado, `b` e o nó `c` calado.
async fn far_apart(dir: &Path) -> (Computer, Computer, Computer) {
    let (_, b, c) = chain(dir).await;
    let node = Node { issuer: true, enabled: true, side: "right".into(), mode: "send".into(), ..b.node.clone() };
    let a = apart(node, dir.join("a-parte"));
    connect(&a, &b).await;
    settle().await;
    (a, b, c)
}

async fn copies(computer: &Computer, text: &'static str) {
    look(computer, move |_| COPIED.set(text.into()));
    settle().await;
}

async fn pastes(computer: &Computer) -> Vec<String> {
    let (tell, told) = tokio::sync::oneshot::channel();
    look(computer, move |_| drop(tell.send(PASTED.with_borrow(Vec::clone))));
    told.await.unwrap()
}

async fn asks(a: &Computer) {
    look(a, |hub| hub.request_clipboard(ID));
    settle().await;
}

async fn late_from_c(b: &Computer, text: &'static str) {
    sleep(PATIENCE + Duration::from_millis(200)).await;
    look(b, move |hub| hub.frame(FAR, CLIPBOARD, text.as_bytes().to_vec()));
    sleep(Duration::from_millis(300)).await;
}

#[tokio::test]
async fn a_late_answer_is_pasted_on_a() {
    let tree = Tree::new("tarde");
    let (a, b, _c) = far_apart(&tree.0).await;
    COPIED.set(String::new());
    asks(&a).await;
    late_from_c(&b, "de c").await;
    assert_eq!(pastes(&a).await, ["de c"]);
    // Não fica contado como entregue: um nó antigo que o recusasse volta a recebê-lo.
    assert_eq!(text_to(&b, ID).await, "");
}

#[tokio::test]
async fn a_late_answer_does_not_erase_a_newer_copy_on_a() {
    let tree = Tree::new("tarde-nova");
    let (a, b, _c) = far_apart(&tree.0).await;
    COPIED.set(String::new());
    copies(&a, "antes").await;
    asks(&a).await;
    copies(&a, "mais novo").await;
    late_from_c(&b, "de c").await;
    assert!(pastes(&a).await.is_empty());
}

#[tokio::test]
async fn after_an_answer_from_b_the_late_one_waits_for_the_next_request() {
    let tree = Tree::new("tarde-depois");
    let (a, b, _c) = far_apart(&tree.0).await;
    COPIED.set("de b".into());
    asks(&a).await;
    late_from_c(&b, "de c").await;
    assert_eq!(pastes(&a).await, ["de b"]);
    asks(&a).await;
    sleep(PATIENCE + Duration::from_millis(300)).await;
    assert_eq!(pastes(&a).await, ["de b", "de c"]);
}
