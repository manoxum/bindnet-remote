use serde::Deserialize;

/// Quando um nó tem de voltar a mostrar o PIN ou a senha deste computador. Ausente: a regra
/// está desligada no painel, ou o painel é antigo.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionRule {
    /// Até que falha se retoma sem perguntar, em minutos (0 = nunca).
    pub resume_minutes: u64,
    /// De quantas em quantas horas se volta a perguntar (0 = nunca).
    pub reask_hours: u64,
    /// Quando foi autorizado, em milissegundos; 0 = trancado. Cresce a cada autorização.
    pub authorized_at: u64,
}
