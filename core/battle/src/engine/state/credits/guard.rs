//! 抵挡先于盾和生命计算，消耗与同一命中的实扣或保命付款一起提交。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn apply_banger_guards(
        &mut self,
        victim: UnitId,
        _action: EffectOrigin<'_>,
        mut damage: f64,
    ) -> Result<f64, String> {
        let target = &self.units[victim];
        if !target.ally || !target.alive() {
            return Ok(damage);
        }
        let front = target.on_row(BattleRow::Front);
        for (&owner, guard) in &self.rules().banger_guards {
            let provider = &self.units[owner];
            if (guard.front_only && !front)
                || !(provider.alive() || provider.pending_zero_on_field())
            {
                continue;
            }
            let available = self.banger(owner);
            if available <= 0. || guard.damage_ratio == 0. {
                continue;
            }
            let rate = if guard.scale_with_shield {
                math::shield(
                    guard.value_per_banger,
                    self.total(owner, Attribute::ShieldBonus)?,
                )?
            } else {
                guard.value_per_banger
            };
            if rate <= 0. {
                continue;
            }
            let capacity = finite(available * rate, "banger guard capacity")?;
            let absorbed = (damage * guard.damage_ratio).min(capacity);
            let cost = if absorbed == capacity {
                available
            } else {
                absorbed / rate
            };
            self.reduce_banger(owner, Request::Delta(-cost));
            damage -= absorbed;
            trace!(
                self,
                "banger_absorbed",
                owner,
                victim,
                _action.label(),
                absorbed
            );
            if damage == 0. {
                break;
            }
        }
        Ok(damage)
    }
}
