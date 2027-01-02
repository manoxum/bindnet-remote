//! Ligar quem vê os UAC, de um agente ao outro. O processo elevado é a fingir, mas as contas são as dele.
use bindnet_uac::view::{Asked, Opened, Tries};
use bindnet_uac::{Identity, PublicKey};

use super::unseen::watching;
use super::*;
use crate::hub::uac::scope::scope;
use crate::hub::uac::{ELEVATED, RETIRED, Scope, Watches, keys};
use crate::ipc::Ask;
use crate::wire::frames::UAC_ENROL;

struct Case {
    a: Computer,
    b: Computer,
    viewer: PublicKey,
    helper: PublicKey,
    dir: std::path::PathBuf,
}

async fn look<T: Send + 'static>(computer: &Computer, ask: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| _ = send.send(ask(hub)))));
    receive.await.unwrap()
}

impl Case {
    async fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bindnet-ligar-uac-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b, _) = watching().await;
        let viewer = keys::identity(&dir, ID).unwrap().public();
        let (own, other) = (dir.clone(), dir.join("windows"));
        look(&a, move |hub| (hub.dir, hub.peers.get_mut(ID).unwrap().trust.mine) = (own, Some(viewer))).await;
        look(&b, move |hub| (hub.dir, hub.peers.get_mut(ID).unwrap().trust.theirs) = (other, Some(viewer))).await;
        ELEVATED.take();
        Self { a, b, viewer, helper: Identity::generate().unwrap().0.public(), dir }
    }

    async fn ask(&self, windows: bool, ask: Ask) {
        let _ = if windows { &self.b } else { &self.a }.events.send(Event::Ask(ask));
        settle().await;
    }

    async fn watch(&self) {
        self.ask(false, Ask::UacWatch { node: ID.into() }).await;
    }

    async fn admit(&self) {
        self.ask(true, Ask::UacAdmit { node: ID.into() }).await;
    }

    async fn watches(&self) -> Watches {
        look(&self.a, |hub| hub.uac_watches(ID, &hub.peers[ID]).unwrap()).await
    }

    async fn admits(&self) -> &'static str {
        look(&self.b, |hub| hub.uac_admits(ID, &hub.peers[ID]).unwrap().state).await
    }

    /// O processo elevado até poder ler o que a pessoa escreve.
    async fn elevated(&self) -> Opened {
        let asked = ELEVATED.with_borrow_mut(|line| {
            let (waiting, hear) = line.as_mut().expect("o agente não procurou o processo elevado");
            let (asked, reply) = Asked::answer(&self.helper, &waiting.try_recv().unwrap(), &mut Tries::default(), std::time::SystemTime::now()).unwrap();
            hear(reply.to_vec());
            asked
        });
        settle().await;
        let revealed = ELEVATED.with_borrow_mut(|line| line.as_mut().unwrap().0.try_recv().unwrap());
        asked.open(&revealed).unwrap()
    }

    async fn says(&self, message: &[u8]) {
        ELEVATED.with_borrow(|line| line.as_ref().unwrap().1(message.into()));
        settle().await;
    }

    fn pinned(&self) -> Option<PublicKey> {
        keys::pinned(&self.dir, ID)
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn whole(case: &Case) {
    let opened = case.elevated().await;
    let shown = case.watches().await;
    assert_eq!((shown.state, shown.code.len()), ("code", 8));
    assert_eq!(opened.confirm(&shown.code), Some(case.viewer), "os dois chegam ao mesmo código e às chaves certas");
    case.says(&[1]).await;
    case.says(&[]).await;
    assert_eq!((case.watches().await.state, case.admits().await), ("typed", "idle"));
    assert_eq!(case.pinned(), None, "falta a pessoa confirmar aqui");
    case.ask(false, Ask::UacPin { node: ID.into(), word: "gira sol".into() }).await;
    assert_eq!(case.pinned(), None, "a palavra só leva letras");
    case.ask(false, Ask::UacPin { node: ID.into(), word: " girassol ".into() }).await;
    assert_eq!((case.pinned(), keys::word(&case.dir, ID).as_deref()), (Some(case.helper), Some("girassol")));
    let told = case.watches().await;
    assert!(told.state == "idle" && told.linked);
}

#[tokio::test]
async fn whoever_watches_may_start_first() {
    let case = Case::new("primeiro").await;
    case.watch().await;
    assert_eq!((case.watches().await.state, case.admits().await), ("waiting", "idle"));
    assert!(ELEVATED.with_borrow(Option::is_none), "sem a vontade da pessoa de lá, nada se abre");
    case.admit().await;
    whole(&case).await;
}

#[tokio::test]
async fn the_windows_may_start_first() {
    let case = Case::new("depois").await;
    case.admit().await;
    assert_eq!(case.admits().await, "waiting");
    case.watch().await;
    whole(&case).await;
}

/// Um agente alterado no Windows não consegue que se fixe nada sem a pessoa pedir daqui.
#[tokio::test]
async fn nothing_is_pinned_that_was_not_asked_here() {
    let case = Case::new("nao-pedido").await;
    let node = || Ask::UacPin { node: ID.into(), word: "girassol".into() };
    look(&case.b, |hub| (1..5).for_each(|kind| drop(hub.peers[ID].links.send(UAC_ENROL, [vec![kind], vec![7; 64]].concat())))).await;
    case.ask(false, node()).await;
    assert_eq!((case.watches().await.state, case.pinned()), ("idle", None));
    case.watch().await;
    case.ask(false, node()).await;
    assert_eq!((case.watches().await.state, case.pinned()), ("waiting", None), "ainda não há código");
}

#[tokio::test]
async fn a_second_reply_changes_nothing() {
    let case = Case::new("segunda").await;
    case.watch().await;
    case.admit().await;
    case.elevated().await;
    let shown = case.watches().await;
    look(&case.b, |hub| hub.peers[ID].links.send(UAC_ENROL, [vec![2], vec![7; 64]].concat())).await;
    settle().await;
    assert_eq!(case.watches().await, shown);
}

#[tokio::test]
async fn a_wrong_code_or_a_closed_window_starts_all_over() {
    for (said, problem) in [(&[0][..], "bateu certo"), (&[], "fechou-se")] {
        let case = Case::new(if said.is_empty() { "fechou" } else { "errado" }).await;
        case.watch().await;
        case.admit().await;
        case.elevated().await;
        case.says(said).await;
        let shown = case.watches().await;
        assert!(shown.state == "failed" && shown.code.is_empty() && shown.problem.contains(problem), "{shown:?}");
        case.ask(false, Ask::UacPin { node: ID.into(), word: "girassol".into() }).await;
        assert_eq!(case.pinned(), None);
    }
}

/// Começar outra vez daqui não aproveita o «sim» que se deu lá à anterior.
#[tokio::test]
async fn each_attempt_needs_both_people_again() {
    let case = Case::new("outra").await;
    case.watch().await;
    case.admit().await;
    ELEVATED.take().unwrap();
    case.watch().await;
    assert!(ELEVATED.with_borrow(Option::is_none));
    assert_eq!(case.admits().await, "idle");
}

#[tokio::test]
async fn the_way_in_is_chosen_here_and_starts_closed() {
    let case = Case::new("por-onde").await;
    let (now, dir) = (|hub: &mut Hub| hub.peers[ID].trust.scope, case.dir.join("windows"));
    let key = look(&case.b, |hub| hub.peers[ID].node.key.clone()).await;
    assert_eq!(look(&case.b, now).await, Scope::No);
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::Local }).await;
    assert_eq!((look(&case.b, now).await, scope(&dir, ID, &key)), (Scope::Local, Scope::Local));
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::No }).await;
    assert_eq!(scope(&dir, ID, &key), Scope::No);
    // «Retirar o acesso» também apaga as de quem já não está na lista.
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::Internet }).await;
    std::fs::write(dir.join("uac/antigo.view"), "internet").unwrap();
    case.ask(true, Ask::UacClear).await;
    assert_eq!((look(&case.b, now).await, scope(&dir, ID, &key), dir.join("uac/antigo.view").exists()), (Scope::No, Scope::No, false));
}

/// Um «Não» que não se guarda vale na mesma, diz-se, e voltar a apresentar-se não o desfaz.
#[tokio::test]
async fn a_choice_that_is_not_saved_closes_and_is_told() {
    let case = Case::new("sem-guardar").await;
    let folder = case.dir.join("windows/uac");
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::Internet }).await;
    std::fs::create_dir_all(folder.join(format!("{ID}.view.novo"))).unwrap();
    let before = std::fs::read(folder.join(format!("{ID}.view"))).unwrap();
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::Local }).await;
    std::fs::write(folder.join(format!("{ID}.view")), before).unwrap();
    let told = look(&case.b, |hub| {
        let (dir, peer) = (hub.dir.clone(), hub.peers.get_mut(ID).unwrap());
        let greeting = peer.greeting.take().unwrap();
        crate::hub::uac::met(&dir, peer, &greeting);
        peer.greeting = Some(greeting);
        (peer.trust.scope, peer.trust.unsaved)
    })
    .await;
    assert_eq!(told, (Scope::No, true));
}

/// O programa só pede a elevação depois de o agente aceitar: recusado, a conta não sobe.
#[tokio::test]
async fn a_locked_node_is_offered_nothing() {
    let case = Case::new("trancado").await;
    let accepted = |hub: &mut Hub| hub.uac_admits(ID, &hub.peers[ID]).map(|admits| (admits.state, admits.accepted));
    case.admit().await;
    assert_eq!(look(&case.b, accepted).await, Some(("waiting", 1)));
    look(&case.b, |hub| hub.session.locks.hold(ID)).await;
    case.admit().await;
    assert_eq!(look(&case.b, accepted).await, None);
}

#[tokio::test]
async fn ending_the_agreement_forgets_the_choice() {
    let case = Case::new("encerrado").await;
    case.ask(true, Ask::UacScope { node: ID.into(), scope: Scope::Internet }).await;
    look(&case.b, |hub| {
        let config = serde_json::json!({"name": "b", "dir": hub.dir, "nodes": [], "stun": ""});
        hub.configure(serde_json::from_value(config).unwrap());
    })
    .await;
    assert!(!case.dir.join(format!("windows/uac/{ID}.view")).exists());
}

/// O que se deu neste acordo retira-se quando ele acaba, e só com a lista verdadeira do servidor.
#[tokio::test]
async fn ending_the_agreement_takes_the_permission_back() {
    let case = Case::new("retirar").await;
    case.watch().await;
    case.admit().await;
    case.elevated().await;
    let file = case.dir.join(format!("windows/uac/{ID}.viewer"));
    assert!(file.exists(), "guarda-se antes de a pessoa escrever o código");
    let viewer = case.viewer;
    RETIRED.set((Some(vec![viewer]), vec![]));
    let gone = |listed: bool| {
        look(&case.b, move |hub| {
            let config = serde_json::json!({"name": "b", "dir": hub.dir, "nodes": [], "stun": "", "listed": listed});
            hub.configure(serde_json::from_value(config).unwrap());
        })
    };
    gone(false).await;
    assert!(RETIRED.with_borrow(|(_, asked)| asked.is_empty()), "sem a lista do servidor não se sabe");
    gone(true).await;
    assert_eq!(RETIRED.with_borrow(|(_, asked)| asked.clone()), [viewer]);
    assert!(file.exists(), "só se esquece depois de se ver que saiu");
    RETIRED.with_borrow_mut(|(listed, _)| *listed = None);
    gone(true).await;
    assert!(file.exists(), "sem se conseguir ler, fica por retirar");
    RETIRED.with_borrow_mut(|(listed, _)| *listed = Some(vec![]));
    gone(true).await;
    assert!(!file.exists());
}
