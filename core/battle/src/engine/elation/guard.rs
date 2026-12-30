//! 每次命中按持有者的抵挡比例消耗好活，可使用不足一点的余额。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn banger_cap(&self, owner: UnitId, guard: &BangerGuard) -> f64 {
        if self.elation_promoted(owner) {
            guard.promoted_max_banger
        } else {
            guard.max_banger
        }
    }

    pub(in crate::engine) fn sync_banger_caps(&mut self) {
        for (&owner, guard) in &self.rules().banger_guards {
            let cap = self.banger_cap(owner, guard);
            if self.banger(owner) > cap {
                self.reduce_banger(owner, Request::Set(cap));
            }
        }
    }

    pub(super) fn reduce_banger(&mut self, owner: UnitId, request: Request) {
        let credits = self
            .turns
            .credits_mut()
            .rev()
            .filter(|(actor, _)| *actor == owner)
            .filter_map(|(_, bonus)| Some(&mut bonus.as_mut()?.banger.remaining));
        let personal = self
            .independents
            .bangers
            .iter_mut()
            .filter_map(|(id, balance, _)| (*id == owner).then_some(balance));
        turn::reduce(credits.chain(personal), request);
    }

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
