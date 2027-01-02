//! 仅正式选敌使用的条件加分。重评时读取本段的施放者变量、目标状态和阵列。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn enemy_target_bonus(
        &self,
        op: BoundOperation,
        target: UnitId,
        bonuses: &[AutoTargetBonus],
        matches: bool,
        neighbors: usize,
    ) -> Result<f64, String> {
        use AutoTargetCheck::*;
        let actor = op.actor();
        let mark = self.selection(actor, op.action()).mark;
        let unit = &self.units[target];
        let rank = self.enemy_rank(target);
        let value = |key| {
            self.units[actor]
                .dynamic_values
                .get_local(key)?
                .ok_or_else(|| format!("missing automatic score variable {actor:?}/{key:?}"))
        };
        let mut score = 0.;
        'bonus: for bonus in bonuses {
            for &condition in &bonus.conditions {
                let applies = match condition {
                    ActorBelow(key, limit) => value(key)? < f64::from(limit),
                    ActorAtLeast(key, limit) => value(key)? >= f64::from(limit),
                    PositiveToughnessAtMost(limit) => {
                        unit.toughness > 0. && unit.toughness <= f64::from(limit)
                    }
                    Weakness(expected) => matches == expected,
                    Unlocked => !unit.toughness_locked()?,
                    Broken(expected) => unit.toughness_broken == expected,
                    Neighbors(n) => neighbors.min(2) == usize::from(n),
                    OwnMark => mark.is_some_and(|id| unit.modifiers.has_source(id, actor)),
                };
                if !applies {
                    continue 'bonus;
                }
            }
            score += f64::from(bonus.by_rank[rank]);
        }
        Ok(score)
    }
}
