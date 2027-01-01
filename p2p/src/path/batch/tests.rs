use super::*;

/// Sem rota por um instante (a mudar de rede), os envios seguintes continuam juntos. Só onde há envio junto.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[tokio::test]
async fn a_passing_error_does_not_end_batching() {
    let from = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    let batch = Batch::new(&from);
    let most = batch.most();
    from.writable().await.unwrap();
    // Difundir sem o ter pedido é recusado em qualquer sistema, e nada tem a ver com enviar juntos.
    let problem = batch.send(&from, &[1; 2400], Some(1200), Some("255.255.255.255:9".parse().unwrap())).unwrap_err();
    assert_eq!((batch.most(), system::unable(&problem)), (most, false), "{problem}");
    assert!(most > 1, "este sistema não envia juntos: nada se provou");
}

#[tokio::test]
async fn packets_sent_together_arrive_apart() {
    let (from, to) = (UdpSocket::bind("127.0.0.1:0").await.unwrap(), UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let (target, data): (_, Vec<u8>) = (to.local_addr().unwrap(), (0..2500u32).map(|n| n as u8).collect());
    let batch = Batch::new(&from);
    for (most, connected) in [(batch.most(), false), (1, false), (batch.most(), true)] {
        batch.0.store(most, Ordering::Relaxed);
        if connected {
            from.connect(target).await.unwrap();
        }
        from.writable().await.unwrap();
        batch.send(&from, &data, Some(1200), (!connected).then_some(target)).unwrap();
        let mut buffer = [0; 4000];
        // Com a máquina ocupada, o Windows entrega-os por outra ordem: o UDP não a promete, e o QUIC não conta com ela.
        let (mut sent, mut got): (Vec<_>, Vec<_>) = (data.chunks(1200).map(<[u8]>::to_vec).collect(), vec![]);
        for _ in 0..sent.len() {
            let size = to.recv(&mut buffer).await.unwrap();
            got.push(buffer[..size].to_vec());
        }
        sent.sort();
        got.sort();
        assert!(got == sent, "{:?}", got.iter().map(Vec::len).collect::<Vec<_>>());
    }
}
