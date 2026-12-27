use std::time::Duration;

use crate::link::{Link, Medium};
use crate::wire::conn::{self, BLUETOOTH, Secret};
use crate::wire::pacts::Pact;

/// Quem sabe ficar de reserva não pode, por isso, demorar mais de um minuto a dar pela queda quando
/// é ele o canal em uso; nem se voltar da reserva com uma leitura longa a meio.
#[tokio::test(start_paused = true)]
async fn a_bluetooth_in_use_is_dropped_in_seconds() {
    for rested in [false, true] {
        let radio = Link::new(Medium { kind: "bluetooth", name: "Bluetooth".into() }, "bluetooth".into(), "b".into(), true);
        let pact = Pact::of(&Secret { id: [78; 16], key: [1; 32], issuer: true });
        radio.introduced(br#"{"parks":true}"#, &pact);
        radio.park(rested);
        // Do outro lado ninguém responde.
        let secret = |issuer| Secret { id: [78; 16], key: [1; 32], issuer };
        let (near, far) = tokio::io::duplex(1 << 20);
        let (mine, theirs) = (secret(true), secret(false));
        let (dialed, _quiet) = tokio::join!(conn::dial(Box::new(near), BLUETOOTH, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
        let (reader, writer) = dialed.unwrap();
        let served = tokio::spawn({
            let radio = radio.clone();
            async move { radio.run(reader, writer, |_, _| {}).await }
        });
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(radio.alive(), rested, "de reserva espera-se mais de um minuto");
        radio.park(false);
        tokio::time::sleep(Duration::from_secs(7)).await;
        assert!(!radio.alive() && served.is_finished());
    }
}
