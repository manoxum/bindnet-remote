use tokio::io::{DuplexStream, duplex};

use super::*;

fn secret(id: u8, issuer: bool, fill: u8) -> Secret {
    Secret { id: [id; 16], key: [fill; 32], issuer }
}

type Dialed = Result<(Reader, Writer)>;
type Accepted = Result<(Reader, Writer, [u8; 16], Claim)>;

async fn connect(client: Secret, server: Secret) -> (Dialed, Accepted) {
    let (a, b) = duplex(1 << 20);
    tokio::join!(dial(Box::new(a), NETWORK, &client), accept(Box::new(b), |id| (*id == server.id).then(|| server.clone())))
}

/// Um pedido como o de quem liga, com a versão que se quiser; devolve também os bytes dele.
async fn ask(version: u8, secret: &Secret) -> (DuplexStream, DuplexStream, Vec<u8>) {
    let (mut near, far) = duplex(1 << 20);
    let mut request = [MAGIC, &[version, NETWORK, secret.issuer as u8], &secret.id, PublicKey::from(&ephemeral().unwrap()).as_bytes()].concat();
    let proof = mac(&secret.key, "client", &[&request]).finalize().into_bytes();
    request.extend(proof);
    near.write_all(&request).await.unwrap();
    (near, far, request)
}

#[tokio::test]
async fn frames_travel_both_ways() {
    let (a, b) = connect(secret(101, true, 1), secret(101, false, 1)).await;
    let ((mut ar, mut aw), (mut br, mut bw, id, claim)) = (a.unwrap(), b.unwrap());
    assert_eq!((id, claim), ([101; 16], Claim { version: OLD, medium: NETWORK }), "por saber o que ele fala, vale a antiga");
    for size in [0, 8, 70_000] {
        aw.write(5, &vec![7; size]).await.unwrap();
        assert_eq!(br.read().await.unwrap(), (5, vec![7; size]));
        bw.write(6, &vec![8; size]).await.unwrap();
        assert_eq!(ar.read().await.unwrap(), (6, vec![8; size]));
    }
}

#[tokio::test]
async fn refuses_wrong_key_and_reflection() {
    for (client, server) in [(secret(102, true, 1), secret(102, false, 2)), (secret(102, true, 1), secret(102, true, 1))] {
        let (a, b) = connect(client, server).await;
        assert!(a.is_err_and(|problem| problem.is::<Refused>()) && b.is_err());
    }
}

/// Apresentados, passam à versão 2; depois de a falarem, a 1 é recusada, venha de quem vier.
#[tokio::test]
async fn the_new_version_stays_once_spoken() {
    let (mine, theirs) = (secret(103, true, 1), secret(103, false, 1));
    Pact::of(&mine).heard(NEW);
    let (a, b) = connect(mine.clone(), theirs.clone()).await;
    let ((_ar, mut aw), (br, _bw, _, claim)) = (a.unwrap(), b.unwrap());
    assert_eq!(claim.version, NEW);
    aw.write(5, b"ola").await.unwrap();
    assert_eq!(confirmed(br).await.unwrap().read().await.unwrap(), (5, b"ola".to_vec()));
    // Nem uma apresentação sem a versão, nem uma recusa, os fazem recuar.
    Pact::of(&mine).heard(0);
    Pact::of(&mine).refused(NEW);
    assert_eq!(Pact::of(&mine).version(), NEW);
    let (_near, far, _) = ask(OLD, &mine).await;
    assert!(accept(Box::new(far), |_| Some(theirs.clone())).await.is_err());
}

/// Apresentou-se num canal autenticado como sabendo a 2: quem só corta ligações pelo caminho não os
/// faz voltar à 1, e um pedido da 1 fica à vista de quem usa o programa.
#[tokio::test]
async fn cutting_connections_does_not_bring_the_old_version_back() {
    let (mine, theirs) = (secret(108, true, 1), secret(108, false, 1));
    let pact = Pact::of(&mine);
    pact.heard(NEW);
    for _ in 0..3 {
        let (near, mut far) = duplex(1 << 10);
        let cut = async move { far.read_exact(&mut [0; REQUEST]).await.unwrap() };
        assert!(tokio::join!(dial(Box::new(near), NETWORK, &mine), cut).0.is_err());
        assert_eq!(pact.version(), NEW);
    }
    assert!(!pact.is_back_to_old());
    let (_near, far, _) = ask(OLD, &mine).await;
    assert!(accept(Box::new(far), |_| Some(theirs.clone())).await.is_err() && pact.is_back_to_old());
}

/// Um nó antigo não conhece a versão 2: fecha sem responder, e da vez seguinte vai a 1.
#[tokio::test]
async fn a_refusal_tries_the_other_version_next() {
    let mine = secret(104, true, 1);
    let pact = Pact::of(&mine);
    for expected in [OLD, NEW, OLD] {
        assert_eq!(pact.version(), expected);
        let (near, mut far) = duplex(1 << 10);
        let old = async move {
            let mut request = [0; REQUEST];
            far.read_exact(&mut request).await.unwrap();
            request[4]
        };
        let (dialed, asked) = tokio::join!(dial(Box::new(near), NETWORK, &mine), old);
        assert!(dialed.is_err_and(|problem| problem.is::<Refused>()));
        assert_eq!(asked, expected);
    }
}

/// Diz cabo e o outro lado vê rede: é recusado antes da resposta, e repete como rede sem perder a versão.
#[tokio::test]
async fn a_refused_cable_comes_back_as_a_network() {
    let (mine, theirs) = (secret(107, true, 1), secret(107, false, 1));
    Pact::of(&mine).heard(NEW);
    for (medium, enters) in [(USB, false), (NETWORK, true)] {
        let (a, b) = duplex(1 << 20);
        let fits = |claim: Claim| if claim.medium == NETWORK { Ok(claim) } else { bail!("outro meio") };
        let (dialed, accepted) = tokio::join!(dial(Box::new(a), medium, &mine), accept_if(Box::new(b), |_| Some(theirs.clone()), fits));
        assert_eq!((dialed.is_ok(), accepted.is_ok()), (enters, enters));
        assert!(enters || dialed.is_err_and(|problem| problem.is::<Refused>()));
        assert_eq!(Pact::of(&mine).version(), NEW);
    }
}

/// Um pedido antigo guardado e repetido prova o acordo mas não tem as chaves: não abre canal.
#[tokio::test(start_paused = true)]
async fn a_replayed_request_never_becomes_a_link() {
    let (mine, theirs) = (secret(105, true, 1), secret(105, false, 1));
    for version in [OLD, NEW] {
        let (_first, _, request) = ask(version, &mine).await;
        for garbage in [vec![], [&20u32.to_be_bytes()[..], &[1; 20]].concat()] {
            let (mut near, far) = duplex(1 << 20);
            near.write_all(&[&request[..], &garbage].concat()).await.unwrap();
            let (reader, ..) = accept(Box::new(far), |_| Some(theirs.clone())).await.unwrap();
            assert!(confirmed(reader).await.is_err());
        }
    }
    assert!(!Pact::of(&mine).refuses_old(), "nem conta como versão 2 falada");
}

/// O meio e a versão vão assinados: trocá-los pelo caminho invalida o pedido.
#[tokio::test]
async fn the_medium_and_the_version_cannot_be_changed_on_the_way() {
    let (mine, theirs) = (secret(106, true, 1), secret(106, false, 1));
    for (at, value) in [(4, OLD), (5, USB)] {
        let (_, _, mut request) = ask(NEW, &mine).await;
        request[at] = value;
        let (mut near, far) = duplex(1 << 10);
        near.write_all(&request).await.unwrap();
        assert!(accept(Box::new(far), |_| Some(theirs.clone())).await.is_err());
    }
}
