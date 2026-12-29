//! Quem está a arrastar, e para onde o arrasto pode levar a janela.

/// O que o centro sabe de um nó quando o arrasto começa.
#[derive(Clone, Debug, Default)]
pub struct Hand {
    pub node: String,
    /// Tem um botão do rato premido aqui.
    pub holds: bool,
    /// Mexeu há pouco: num GNOME o arrasto pode vir só de teclas dele.
    pub steers: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Dragger {
    /// Quem está sentado neste computador: a janela vai para o nó da borda.
    #[default]
    Person,
    /// Um nó que controla este: a janela só pode ir para ele próprio, que já a vê e já a controla.
    Node(String),
    /// Veio de fora e não se sabe de quem: não vai para ninguém.
    Unknown,
}

impl Dragger {
    /// `injected`: o sistema diz que o botão premido foi posto por este programa.
    pub fn of(injected: bool, hands: &[Hand]) -> Dragger {
        let holding: Vec<&Hand> = hands.iter().filter(|hand| hand.holds).collect();
        let steering: Vec<&Hand> = hands.iter().filter(|hand| hand.steers).collect();
        match (holding.as_slice(), steering.as_slice()) {
            ([one], _) => Dragger::Node(one.node.clone()),
            ([], []) if !injected => Dragger::Person,
            ([], [one]) if !injected => Dragger::Node(one.node.clone()),
            _ => Dragger::Unknown,
        }
    }

    /// Confirmado ao largar: um botão injetado nunca passa por arrasto da pessoa daqui.
    pub fn confirmed(self, injected: bool) -> Dragger {
        if injected && self == Dragger::Person { Dragger::Unknown } else { self }
    }

    pub fn allows(&self, node: &str) -> bool {
        match self {
            Dragger::Person => true,
            Dragger::Node(dragger) => dragger == node,
            Dragger::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hand(node: &str, holds: bool, steers: bool) -> Hand {
        Hand { node: node.into(), holds, steers }
    }

    #[test]
    fn a_remote_drag_only_reaches_the_node_that_drags() {
        let drag = Dragger::of(true, &[hand("a", true, true), hand("c", false, false)]);
        assert_eq!(drag, Dragger::Node("a".into()));
        assert!(drag.allows("a") && !drag.allows("c"));
        // Por teclas de um nó, sem botão injetado: o mesmo.
        assert_eq!(Dragger::of(false, &[hand("a", false, true)]), Dragger::Node("a".into()));
    }

    #[test]
    fn only_the_person_here_reaches_any_neighbour() {
        let drag = Dragger::of(false, &[hand("a", false, false)]);
        assert!(drag.allows("a") && drag.allows("c"));
        assert!(!drag.confirmed(true).allows("a"));
    }

    #[test]
    fn a_drag_of_unknown_hands_goes_nowhere() {
        for hands in [vec![], vec![hand("a", false, true)], vec![hand("a", true, true), hand("c", true, true)]] {
            assert_eq!(Dragger::of(true, &hands), Dragger::Unknown, "{hands:?}");
        }
        assert_eq!(Dragger::of(false, &[hand("a", false, true), hand("c", false, true)]), Dragger::Unknown);
    }
}
