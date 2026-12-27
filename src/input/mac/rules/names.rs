//! Nomes dos monitores: sempre os mesmos para o mesmo monitor, para a célula dele se manter.

/// O que o sistema diz de um monitor.
pub struct Panel {
    pub builtin: bool,
    pub model: u32,
    pub serial: u32,
}

pub fn names(panels: &[Panel]) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for panel in panels {
        let name = match panel {
            Panel { builtin: true, .. } => "Integrado".to_string(),
            Panel { model, serial: 0, .. } => format!("Externo {model:X}"),
            Panel { model, serial, .. } => format!("Externo {model:X}-{serial:X}"),
        };
        // Dois monitores iguais sem número de série.
        let twins = names.iter().filter(|other| **other == name || other.starts_with(&format!("{name} ("))).count();
        names.push(if twins == 0 { name } else { format!("{name} ({})", twins + 1) });
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_repeat() {
        let panel = |builtin, model, serial| Panel { builtin, model, serial };
        let list = names(&[panel(true, 1, 0), panel(false, 0xA0B, 0), panel(false, 0xA0B, 0), panel(false, 0xA0B, 0x1F)]);
        assert_eq!(list, ["Integrado", "Externo A0B", "Externo A0B (2)", "Externo A0B-1F"]);
    }
}
