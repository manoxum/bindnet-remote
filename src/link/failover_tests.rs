use std::sync::Arc;
use std::time::Duration;

use tokio::time::advance;

use super::{Link, Medium, Rules, Session, Set};
use crate::wire::conn::Secret;
use crate::wire::frames::{AUDIO, KEY, MOTION, PING, PONG};
use crate::wire::pacts::Pact;

fn link(name: &str) -> Arc<Link> {
    let medium = Medium { kind: "network", name: name.into() };
    Link::new(medium, name.into(), name.into(), true)
}

#[tokio::test(start_paused = true)]
async fn a_quiet_link_loses_its_turn_and_files_leave_the_control_medium() {
    let set = Set::new(true);
    let (cable, radio) = (link("cabo"), link("radio"));
    assert!(set.add(cable.clone()) && set.add(radio.clone()));
    let control = set.of(Session::Control).unwrap();
    let other = if Arc::ptr_eq(&control, &cable) { radio } else { cable };
    // Parado, os ficheiros usam os dois ao mesmo tempo.
    assert_eq!(set.bulk().len(), 2);
    assert!(set.send(MOTION, vec![0; 8]));
    let routes = set.bulk();
    assert!(routes.len() == 1 && Arc::ptr_eq(&routes[0].link, &other) && !routes[0].shared);
    // O ping do cabo fica sem resposta; o do rádio não.
    control.ask();
    other.ask();
    advance(Duration::from_millis(600)).await;
    other.touch();
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &other), "o canal calado perde a vez");
    // O movimento que ficou por enviar já foi pelo outro: aqui só podia chegar atrasado.
    assert!(!control.alive());
}

#[tokio::test(start_paused = true)]
async fn bluetooth_carries_files_only_as_a_last_resort() {
    let set = Set::new(true);
    let radio = Link::new(Medium { kind: "bluetooth", name: "Bluetooth".into() }, "bluetooth".into(), "b".into(), true);
    let cable = link("cabo");
    set.add(radio.clone());
    assert!(Arc::ptr_eq(&set.spare(None)[0].link, &radio));
    set.add(cable.clone());
    let routes = set.spare(Some("cabo"));
    // Partilhar o cabo com o controle é mais rápido do que o Bluetooth livre.
    assert!(routes.len() == 1 && routes[0].shared && Arc::ptr_eq(&routes[0].link, &cable));
    cable.close();
    assert!(Arc::ptr_eq(&set.spare(None)[0].link, &radio));
}

#[tokio::test(start_paused = true)]
async fn services_give_way_to_sound_on_its_own() {
    let set = Set::new(true);
    let direct = Link::new(Medium { kind: "p2p", name: "Internet direta".into() }, "p2p".into(), "p".into(), true);
    set.add(direct.clone());
    set.respect(Rules::ALL);
    assert_eq!(set.taken_or_playing(), None, "parado, os serviços podem usar tudo");
    direct.send_media(AUDIO, vec![0; 100], 1 << 20);
    // Sem imagem nem gestos, só os serviços reparam no som.
    assert_eq!(set.taken(), None);
    let taken = set.taken_or_playing();
    let routes = set.spare(taken.as_deref());
    assert!(routes.len() == 1 && routes[0].shared, "a mesma ligação, com folga para o som");
    advance(Duration::from_secs(4)).await;
    assert_eq!(set.taken_or_playing(), None, "calado o som, voltam a ter tudo");
}

/// Uma medida que demora isto a voltar.
async fn answer(link: &Link, after: Duration) {
    link.ask();
    advance(after).await;
    loop {
        if let (PING, data) = link.queue.next().await {
            return link.arrived(PONG, data, &mut |_, _| {});
        }
    }
}

/// Com o cabo e o hotspot ligados, o controle vai pelo que quase sempre responde primeiro, mesmo que
/// a mediana do outro seja melhor, e não salta de um para o outro.
#[tokio::test(start_paused = true)]
async fn control_follows_the_p95_without_swinging() {
    let set = Set::new(true);
    let (cable, hotspot) = (link("cabo"), link("hotspot"));
    set.add(hotspot.clone());
    for at in 0..16 {
        answer(&hotspot, Duration::from_micros(if at % 5 == 0 { 36_000 } else { 300 })).await;
    }
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &hotspot));
    set.add(cable.clone());
    answer(&cable, Duration::from_micros(450)).await;
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &cable));
    // O cabo piora logo a seguir: espera-se antes de trocar outra vez.
    for _ in 0..32 {
        answer(&hotspot, Duration::from_micros(200)).await;
        answer(&cable, Duration::from_millis(2)).await;
    }
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &cable), "acabou de trocar");
    set.send(KEY, vec![0, 30, 1]);
    advance(Duration::from_secs(6)).await;
    answer(&hotspot, Duration::from_micros(200)).await;
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &cable), "com uma tecla premida não se troca");
    set.send(KEY, vec![0, 30, 0]);
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &cable), "em uso, só depois de provado (ver set/trial.rs)");
    advance(Duration::from_secs(2)).await;
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &hotspot));
}

#[tokio::test(start_paused = true)]
async fn bluetooth_is_quiet_while_the_network_answers() {
    let set = Set::new(true);
    let radio = Link::new(Medium { kind: "bluetooth", name: "Bluetooth".into() }, "bluetooth".into(), "b".into(), true);
    let network = link("rede");
    assert!(set.add(radio.clone()) && set.add(network.clone()));
    answer(&network, Duration::from_millis(1)).await;
    let asks = || std::iter::from_fn(|| radio.queue.between(1 << 20, false)).filter(|(kind, _)| *kind == PING).count();
    let pact = Pact::of(&Secret { id: [77; 16], key: [1; 32], issuer: true });
    // Um celular antigo fecharia o canal ao fim de cinco segundos sem o ouvir: continua a medir-se.
    set.tend();
    assert_eq!(radio.patience(), Duration::from_secs(5));
    radio.introduced(br#"{"parks":true}"#, &pact);
    set.tend();
    assert!(radio.patience() > Duration::from_secs(60) && asks() == 0);
    // A rede cala-se: pergunta-se logo por Bluetooth, antes de a dar por perdida.
    set.of(Session::Control);
    network.ask();
    advance(Duration::from_millis(200)).await;
    assert!(network.silent() && !network.stale());
    set.of(Session::Control);
    assert_eq!(asks(), 1);
}
