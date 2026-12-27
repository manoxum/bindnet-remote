//! A cor de cada nó: sai do identificador, por isso é sempre a mesma, em qualquer computador e
//! depois de reiniciar.
use std::collections::BTreeMap;

/// Distinguem-se entre si e do fundo, claro ou escuro, com o nome a branco por cima.
const COLORS: [&str; 10] = ["#2f6fed", "#d6336c", "#2b8a3e", "#c2410c", "#7c3aed", "#0f7f94", "#a16207", "#be123c", "#4d7c0f", "#a21caf"];

fn favourite(id: &str) -> usize {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    (hash % COLORS.len() as u64) as usize
}

pub fn color(id: &str) -> &'static str {
    COLORS[favourite(id)]
}

/// Entre os que estão cá ao mesmo tempo ninguém repete: quem chegou depois fica com a livre
/// seguinte enquanto o outro cá estiver.
#[derive(Default)]
pub struct Colors(BTreeMap<String, usize>);

impl Colors {
    pub fn keep<'a>(&mut self, present: impl Iterator<Item = &'a String> + Clone) {
        self.0.retain(|id, _| present.clone().any(|one| one == id));
        for id in present {
            if !self.0.contains_key(id) {
                let first = favourite(id);
                let free = (0..COLORS.len()).map(|step| (first + step) % COLORS.len()).find(|at| !self.0.values().any(|taken| taken == at));
                self.0.insert(id.clone(), free.unwrap_or(first));
            }
        }
    }

    pub fn of(&self, id: &str) -> &'static str {
        self.0.get(id).map_or_else(|| color(id), |&at| COLORS[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_keeps_its_color_and_nobody_shares_one() {
        let ids: Vec<String> = (0..10).map(|n| format!("node-{n}")).collect();
        let mut colors = Colors::default();
        colors.keep(ids.iter().take(1));
        assert_eq!(colors.of(&ids[0]), color(&ids[0]));
        colors.keep(ids.iter());
        assert_eq!(colors.of(&ids[0]), color(&ids[0]), "quem já cá estava não muda");
        assert_eq!(ids.iter().map(|id| colors.of(id)).collect::<std::collections::BTreeSet<_>>().len(), 10);
        // Sozinho, volta à sua.
        colors.keep(ids.iter().skip(9));
        colors.keep([].iter());
        colors.keep(ids.iter().skip(9));
        assert_eq!(colors.of(&ids[9]), color(&ids[9]));
    }
}
