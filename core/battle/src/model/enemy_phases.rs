//! 在开战前检查后续阶段，包括本次试算可能到不了的阶段。
use super::{ActionKind, Scenario};
use std::collections::BTreeSet;

impl Scenario {
    pub(crate) fn validate_enemy_phases(&self) -> Result<(), String> {
        for (id, phases) in &self.mechanics.enemy_phases {
            let enemies = self.waves.iter().flatten().filter(|unit| unit.id == *id);
            if id.trim().is_empty()
                || enemies.count() != 1
                || self.allies.iter().any(|unit| unit.id == *id)
                || self
                    .mechanics
                    .memosprites
                    .iter()
                    .any(|sprite| sprite.unit.id == *id)
            {
                return Err(format!(
                    "enemy_phases requires a unique enemy instance {id:?}"
                ));
            }
            if phases.len() >= u32::MAX as usize {
                return Err(format!("too many phases for enemy {id:?}"));
            }
            for (index, phase) in phases.iter().enumerate() {
                let number = index + 2;
                if !phase.max_hp.is_finite() || phase.max_hp <= 0.0 {
                    return Err(format!("invalid max_hp for enemy {id:?} phase {number}"));
                }
                if phase.toughness.is_some_and(|t| !t.is_finite() || t <= 0.0) {
                    return Err(format!("invalid toughness for enemy {id:?} phase {number}"));
                }
                let Some(actions) = &phase.actions else {
                    continue;
                };
                let mut ids = BTreeSet::new();
                if !actions
                    .iter()
                    .any(|a| matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
                {
                    return Err(format!(
                        "enemy {id:?} phase {number} needs a normal turn action"
                    ));
                }
                for action in actions {
                    if action.id.trim().is_empty() || !ids.insert(&action.id) {
                        return Err(format!(
                            "invalid action ID {:?} for enemy {id:?} phase {number}",
                            action.id
                        ));
                    }
                    #[expect(deprecated, reason = "校验旧专属余额与普通能量费用互斥")]
                    if action.kind == ActionKind::Ultimate
                        && (self.mechanics.resources.contains_key(id)
                            || self.mechanics.ultimate_resources.contains_key(id))
                        && action.energy_cost != 0.0
                    {
                        return Err(format!(
                            "ultimate resource for {id:?} phase {number} requires zero energy_cost"
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
