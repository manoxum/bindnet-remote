//! O que ficou autorizado: vem da janela elevada, mostra-se dos dois lados e retira-se por partes.
use super::*;
use crate::hub::uac::given::Given;

const ALL: Grant = Grant { view: true, far: true, unlock: true, stopped: false };

async fn here(case: &Case) -> Option<Given> {
    look(&case.b, |hub| hub.uac_admits(ID, &hub.peers[ID]).map(|admits| admits.given)).await
}

/// Espera que o Windows volte a olhar para o que está gravado.
async fn looked(case: &Case) {
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    for computer in [&case.b, &case.a] {
        look(computer, |hub| hub.tick()).await;
        settle().await;
    }
}

#[tokio::test(start_paused = true)]
async fn both_sides_show_what_the_window_gave() {
    let case = Case::new("dado").await;
    looked(&case).await;
    assert_eq!(case.watches().await.given, Some(Given { uac: "no", pin: false }));
    case.watch().await;
    case.admit().await;
    case.elevated().await;
    GRANTED.set(Some(ALL));
    case.says(&[ALL.byte()]).await;
    let all = Given { uac: "internet", pin: true };
    assert_eq!((case.watches().await.given, here(&case).await), (Some(all), Some(all)));
    GRANTED.set(Some(Grant { stopped: true, ..ALL }));
    looked(&case).await;
    assert!(case.watches().await.pin_stopped, "seis PIN errados vêem-se nos dois");
}

/// Vale logo, pede-se ao serviço até ele o tirar, e só se tira o que se pediu.
#[tokio::test(start_paused = true)]
async fn each_part_is_taken_at_once() {
    let case = Case::new("por-partes").await;
    GRANTED.set(Some(ALL));
    looked(&case).await;
    case.ask(true, Ask::UacTake { node: ID.into(), part: Part::View }).await;
    let left = Some(Given { uac: "no", pin: true });
    assert_eq!((here(&case).await, case.watches().await.given), (left, left));
    assert_eq!(RETIRED.with_borrow(|(_, asked)| asked.clone()), [(case.viewer, Taken::View)]);
    // O serviço já o fez: deixa de se pedir, e o PIN fica.
    GRANTED.set(Some(Grant { unlock: true, ..Grant::default() }));
    looked(&case).await;
    RETIRED.take();
    looked(&case).await;
    assert!(RETIRED.with_borrow(|(_, asked)| asked.is_empty()));
    assert_eq!(here(&case).await, Some(Given { uac: "no", pin: true }));
}

/// Retirou e voltou a autorizar na janela: conta a janela.
#[tokio::test(start_paused = true)]
async fn the_window_gives_again_what_was_taken() {
    let case = Case::new("outra-vez").await;
    GRANTED.set(Some(ALL));
    case.ask(true, Ask::UacClear).await;
    assert_eq!(here(&case).await, Some(Given { uac: "no", pin: false }));
    case.watch().await;
    case.admit().await;
    case.elevated().await;
    case.says(&[ALL.byte()]).await;
    assert_eq!(here(&case).await, Some(Given { uac: "internet", pin: true }));
}

/// Enquanto não se retira o de um acordo anterior, não serve no novo.
#[tokio::test(start_paused = true)]
async fn a_past_agreement_gives_nothing() {
    let case = Case::new("anterior").await;
    GRANTED.set(Some(ALL));
    assert!(crate::hub::uac::record(&case.dir.join("windows"), ID, "acordo anterior", &case.viewer));
    looked(&case).await;
    assert_eq!(here(&case).await, Some(Given { uac: "no", pin: false }));
}
