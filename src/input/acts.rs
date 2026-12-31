//! Os gestos que chegam para este computador, por ordem.
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::{Act, Host, Input, Presence};

/// Tira o próximo gesto, juntando os movimentos e o texto que já estejam à espera.
pub async fn next_act(acts: &mut UnboundedReceiver<Act>, spare: &mut Option<Act>) -> Option<Act> {
    let mut act = match spare.take() {
        Some(act) => act,
        None => acts.recv().await?,
    };
    while let Act::Motion(..) | Act::Point(..) | Act::Text(_) = act {
        match (&mut act, acts.try_recv()) {
            (Act::Motion(x, y), Ok(Act::Motion(dx, dy))) => (*x, *y) = (*x + dx, *y + dy),
            (Act::Point(x, y), Ok(Act::Point(nx, ny))) => (*x, *y) = (nx, ny),
            (Act::Text(text), Ok(Act::Text(more))) => text.push_str(&more),
            (_, Ok(other)) => {
                *spare = Some(other);
                break;
            }
            _ => break,
        }
    }
    Some(act)
}

/// Largares que o sistema não aceitou: repetem-se assim que voltar a obedecer.
#[derive(Default)]
struct Owed(Vec<Act>);

impl Owed {
    /// Depois de cada gesto. Devolve os largares a repetir agora.
    fn after(&mut self, act: Act, done: bool) -> Vec<Act> {
        if let Act::Key(code, down) | Act::Button(code, down) = act {
            // Premido de novo ou outra vez largado: a dívida antiga já não vale.
            self.0.retain(|owed| !matches!(owed, Act::Key(old, _) | Act::Button(old, _) if *old == code));
            if !done && !down {
                self.0.push(act);
            }
        }
        if done { std::mem::take(&mut self.0) } else { vec![] }
    }
}

/// No Windows só o ecrã seguro (UAC, bloqueio) recusa gestos, e passa sozinho: quem avisa é
/// `Input::Blocked`. Dizer que este computador já não se deixa controlar fazia os outros nós pararem de
/// mandar gestos, e sem um gesto aceite nunca se voltava atrás.
const REFUSAL_PASSES: bool = cfg!(windows);

/// Se o sistema aceita os gestos: só as mudanças se registam e se contam.
#[derive(Default)]
struct Failing(bool);

impl Failing {
    /// Depois de cada gesto. Devolve o que há a dizer; vazio: voltou a funcionar.
    fn after(&mut self, result: anyhow::Result<()>, passes: bool) -> Option<Input> {
        if result.is_err() == self.0 {
            return None;
        }
        self.0 = !self.0;
        match &result {
            Ok(()) => eprintln!("mexer neste computador voltou a funcionar"),
            Err(problem) => eprintln!("falhou mexer neste computador: {problem:#}"),
        }
        let text = result.err().map(|problem| format!("Não é possível usar o rato e o teclado deste computador: {problem:#}"));
        (!passes).then(|| Input::Problem(text.unwrap_or_default()))
    }
}

/// Injeta neste computador, por ordem. Um gesto falhado não para os seguintes.
pub async fn inject(host: Arc<Host>, mut acts: UnboundedReceiver<Act>, presence: Arc<Presence>, problems: UnboundedSender<Input>) {
    let (mut spare, mut failing, mut owed) = (None, Failing::default(), Owed::default());
    #[cfg(target_os = "macos")]
    let _watching = tokio::spawn(host.clone().watch(problems.clone()));
    #[cfg(not(target_os = "linux"))]
    let mut repeat = super::repeat::Repeat::default();
    loop {
        #[cfg(target_os = "linux")]
        let next = next_act(&mut acts, &mut spare).await;
        // Os gestos à espera passam à frente das repetições.
        #[cfg(not(target_os = "linux"))]
        let next = tokio::select! {
            biased;
            act = next_act(&mut acts, &mut spare) => act.inspect(|act| repeat.see(act)),
            act = repeat.next() => Some(act),
        };
        let Some(act) = next else { return };
        presence.begin().await;
        // Um gesto que não é de tecla nem de botão só serve para saber que o sistema voltou.
        let key = matches!(act, Act::Key(..) | Act::Button(..)).then(|| act.clone());
        let result = host.act(act).await;
        if let Some(key) = key.as_ref().filter(|_| result.is_ok()) {
            presence.note(key);
        }
        for again in owed.after(key.unwrap_or(Act::Motion(0.0, 0.0)), result.is_ok()) {
            if host.act(again.clone()).await.is_ok() {
                presence.note(&again);
            }
        }
        presence.end();
        if let Some(problem) = failing.after(result, REFUSAL_PASSES) {
            let _ = problems.send(problem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_release_is_done_again() {
        let mut owed = Owed::default();
        assert!(owed.after(Act::Key(46, false), false).is_empty());
        assert!(owed.after(Act::Key(30, false), false).is_empty());
        assert!(owed.after(Act::Motion(1.0, 0.0), false).is_empty());
        // O A voltou a ser premido: já não se larga por conta própria.
        assert_eq!(owed.after(Act::Key(30, true), true), [Act::Key(46, false)]);
        assert!(owed.after(Act::Motion(1.0, 0.0), true).is_empty());
    }

    /// Um UAC no Windows: os outros nós têm de continuar a poder entrar quando ele sair.
    #[test]
    fn a_passing_refusal_does_not_close_this_computer() {
        let refused = || Err(anyhow::anyhow!("ecrã seguro"));
        let mut windows = Failing::default();
        assert!(windows.after(refused(), true).is_none());
        assert!(windows.after(Ok(()), true).is_none());
        let mut others = Failing::default();
        assert!(matches!(others.after(refused(), false), Some(Input::Problem(text)) if text.contains("ecrã seguro")));
        assert!(others.after(refused(), false).is_none(), "só se diz uma vez");
        assert!(matches!(others.after(Ok(()), false), Some(Input::Problem(text)) if text.is_empty()));
    }

    #[tokio::test]
    async fn late_motions_merge_but_clicks_stay_in_order() {
        let (send, mut acts) = tokio::sync::mpsc::unbounded_channel();
        for act in [Act::Motion(1.0, 1.0), Act::Motion(2.0, 0.0), Act::Button(272, true), Act::Motion(1.0, 0.0)] {
            send.send(act).unwrap();
        }
        drop(send);
        let (mut spare, mut seen) = (None, vec![]);
        while let Some(act) = next_act(&mut acts, &mut spare).await {
            seen.push(act);
        }
        assert_eq!(seen, [Act::Motion(3.0, 1.0), Act::Button(272, true), Act::Motion(1.0, 0.0)]);
    }
}
