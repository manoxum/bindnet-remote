use super::*;

/// Reproduz o bug corrigido em `share_source` do Windows: antes, quando a captura morria com um
/// erro fatal (fora da família DEVICE_REMOVED/RESET/HUNG, que se recupera sozinha), a tarefa
/// ficava presa num `pending().await` em vez de largar `output` — por isso `media.recv()` nunca
/// via `None`, `runner::run()` nunca devolvia e a `Cast` ficava viva-mas-morta para sempre. Este
/// teste simula o canal a fechar-se de facto (o comportamento já corrigido) e confirma que um
/// pedido novo com a mesma `Key` abre uma captura nova, em vez de se juntar à morta.
#[tokio::test(start_paused = true)]
async fn a_fatal_failure_lets_a_new_request_open_a_fresh_capture() {
    let studio = Studio::default();
    let casts = studio.casts();
    let mut a = sit(&casts, SEE, 20000);
    sleep(Duration::from_millis(1)).await;
    assert_eq!(studio.0.lock().unwrap().len(), 1, "a primeira captura abriu");

    // A captura morre de vez: avisa quem vê e larga o seu lado do canal (não fica pendurada).
    studio.say(0, Media::Problem("erro fatal, não é perda da placa gráfica".into()));
    studio.0.lock().unwrap().remove(0);
    assert_eq!(a.0.recv().await, Some(Media::Problem("erro fatal, não é perda da placa gráfica".into())));
    assert_eq!(a.0.recv().await, None, "quem via fica a saber que a captura morreu de vez");

    // Quem via fecha e larga a sua cadeira; sem ninguém, a `Cast` morta liberta-se.
    drop(a);
    sleep(Duration::from_millis(1)).await;

    // Reabrir com os mesmos parâmetros (mesma `Key`) tem de abrir uma captura nova, não ficar
    // presa sem nenhuma: por isso `studio` volta a ganhar uma entrada, e a nova entrega imagem.
    let mut b = sit(&casts, SEE, 20000);
    sleep(Duration::from_millis(1)).await;
    assert_eq!(studio.0.lock().unwrap().len(), 1, "abriu uma captura nova em vez de ficar sem nenhuma");
    for media in [info(1920), image(true, 1)] {
        studio.say(0, media);
    }
    assert_eq!(b.all().await, [info(1920), image(true, 1)], "a captura nova entrega imagem normalmente");
}
