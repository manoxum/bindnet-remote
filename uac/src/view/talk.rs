//! Uma conversa do princípio ao fim, do lado do ajudante: quando se olha para o pedido, o que se manda e o que se faz
//! com cada resposta. Não toca no Windows: quem capta e carrega é o `Stage`.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::answer::{Act, Desk};
use super::picture::{Look, local, over, refused};
use super::{Channel, Prompt};
use crate::{Key, Refused};

/// Entre duas capturas, e sempre a este ritmo: uma imagem que saísse logo que algo muda dizia ao agente quando se
/// carrega numa tecla.
const PACE: Duration = Duration::from_millis(500);
/// Enquanto não houver a primeira imagem: o pedido nasce do tamanho do ecrã, e só depois se desenha.
const EAGER: Duration = Duration::from_millis(40);
/// Um sinal, mesmo sem nada a dizer.
const BEAT: Duration = Duration::from_millis(200);

/// O ecrã seguro, visto e tocado pelo ajudante.
pub trait Stage {
    /// O pedido, se não houver dúvida de que é ele. Com erro, deixou de se poder mostrar e a conversa acaba.
    fn look(&mut self) -> Result<Option<Look>, Refused>;
    /// Alguém mexeu no próprio computador desde que o pedido apareceu: a resposta passa a ser de lá. Só o «Não» da Esc
    /// continua a valer daqui.
    fn local(&mut self) -> bool;
    /// Confere tudo outra vez e carrega; `false`: já não era o que se captou, e nada se fez.
    fn act(&mut self, prompt: Prompt, act: &Act) -> bool;
}

/// Para o registo e para o ensaio: nunca o que se viu nem onde se carregou.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub done: u32,
    pub refused: u32,
    /// O máximo de recusas seguidas.
    pub streak: u32,
    now: u32,
}

pub struct Talk {
    channel: Channel,
    /// Nasce com a primeira imagem, que diz de que pedido é.
    desk: Option<(Prompt, Desk)>,
    queue: VecDeque<Vec<u8>>,
    looked: Option<Instant>,
    beat: Option<Instant>,
    count: Count,
    /// Já se disse a quem vê que só se responde lá.
    local: bool,
}

impl Talk {
    pub fn new(channel: Channel) -> Self {
        Self { channel, desk: None, queue: VecDeque::new(), looked: None, beat: None, count: Count::default(), local: false }
    }

    pub fn count(&self) -> Count {
        self.count
    }

    /// O que se recebeu. `Ok(false)`: quem via saiu. Com erro, a conversa acabou.
    pub fn hear(&mut self, message: &[u8], now: Instant, stage: &mut impl Stage) -> Result<bool, Refused> {
        let content = self.channel.open(message, now)?;
        let lag = self.channel.lag(now);
        let Some((prompt, desk)) = self.desk.as_mut() else {
            // Sem imagem só se pode dar sinal.
            return if content.is_empty() { Ok(true) } else { Err(Refused::Malformed) };
        };
        let act = desk.hear(&content, now, lag, || stage.look().ok().flatten())?;
        let done = match act {
            Act::Nothing => return Ok(true),
            Act::Leave => return Ok(false),
            Act::Refuse => false,
            Act::Press(Key::Escape) => stage.act(*prompt, &act),
            Act::Click(..) | Act::Press(_) => !stage.local() && stage.act(*prompt, &act),
        };
        if done {
            (self.count.done, self.count.now) = (self.count.done + 1, 0);
        } else {
            self.count.refused += 1;
            self.count.now += 1;
            self.count.streak = self.count.streak.max(self.count.now);
            self.queue.push_back(refused());
        }
        Ok(true)
    }

    /// A mensagem seguinte a mandar, se houver. Chama-se até dar `None`, e cifra-se só aqui, para não envelhecer.
    pub fn next(&mut self, now: Instant, stage: &mut impl Stage) -> Result<Option<Vec<u8>>, Refused> {
        self.channel.alive(now)?;
        if self.queue.is_empty() && self.wait(now, self.looked, self.pace()).is_zero() {
            self.looked = Some(now);
            if let Some(look) = stage.look()? {
                self.show(look)?;
            }
            // Só depois da primeira imagem, para quem vê saber de que se fala.
            if self.desk.is_some() && !self.local && stage.local() {
                self.local = true;
                self.queue.push_back(local());
            }
        }
        let content = match self.queue.pop_front() {
            Some(content) => content,
            None if self.wait(now, self.beat, BEAT).is_zero() => vec![],
            None => return Ok(None),
        };
        self.beat = Some(now);
        self.channel.seal(&content, now).map(Some)
    }

    fn show(&mut self, look: Look) -> Result<(), Refused> {
        let prompt = look.prompt;
        let (own, desk) = self.desk.get_or_insert_with(|| (prompt, Desk::new(prompt)));
        // Outro pedido, ou outra janela: outra conversa, que volta a exigir «Responder».
        if *own != prompt {
            return Err(Refused::Session);
        }
        self.queue.extend(desk.show(look).into_iter().flatten());
        Ok(())
    }

    fn pace(&self) -> Duration {
        if self.desk.is_some() { PACE } else { EAGER }
    }

    fn wait(&self, now: Instant, last: Option<Instant>, every: Duration) -> Duration {
        last.map_or(Duration::ZERO, |last| every.saturating_sub(now.duration_since(last)))
    }

    /// Quanto se pode esperar por uma resposta antes de chamar `next` outra vez.
    pub fn idle(&self, now: Instant) -> Duration {
        self.wait(now, self.looked, self.pace()).min(self.wait(now, self.beat, BEAT))
    }

    /// O pedido saiu: diz-se, para quem via não ficar na dúvida.
    pub fn end(mut self, now: Instant) -> Option<Vec<u8>> {
        self.channel.seal(&over(), now).ok()
    }
}
