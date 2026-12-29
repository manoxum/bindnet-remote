//! A regra, igual à do backend (`remotecontrol/resume`); `vectors.json` são os mesmos casos.
use std::time::Duration;

use crate::ipc::SessionRule;

/// O que se sabe de uma sessão autorizada quando se quer retomar.
pub struct Moment {
    /// Tempo sem ligação (zero: nunca caiu).
    pub gap: Duration,
    /// Quem pede é o mesmo que já estava (`boot` igual).
    pub same_asker: bool,
    /// Os serviços deste computador pararam entretanto.
    pub restarted: bool,
    /// Desde a autorização.
    pub age: Duration,
}

impl SessionRule {
    pub fn expired(&self, age: Duration) -> bool {
        self.reask_hours > 0 && age >= Duration::from_secs(self.reask_hours * 3600)
    }

    /// A sessão volta sem perguntar? Na dúvida, pergunta-se.
    pub fn resume(&self, moment: &Moment) -> bool {
        !moment.restarted && moment.same_asker && !self.expired(moment.age) && moment.gap <= Duration::from_secs(self.resume_minutes * 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_cases() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("vectors.json")).unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let number = |name: &str| case[name].as_i64().unwrap();
            let flag = |name: &str| case[name].as_bool().unwrap();
            let rule = SessionRule { resume_minutes: number("resumeMinutes") as u64, reask_hours: number("reaskHours") as u64, authorized_at: 1 };
            // Uma idade negativa (relógio atrasado) nunca retoma.
            let resumes = number("ageSeconds") >= 0
                && rule.resume(&Moment {
                    gap: Duration::from_secs(number("gapSeconds") as u64),
                    same_asker: flag("sameAsker"),
                    restarted: flag("restarted"),
                    age: Duration::from_secs(number("ageSeconds") as u64),
                });
            assert_eq!(resumes, flag("resume"), "{}", case["name"]);
        }
    }
}
