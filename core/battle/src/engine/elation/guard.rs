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
        for (&owner, guard) in &self.input.mechanics.banger_guards {
            let excess = self.banger(owner) - self.banger_cap(owner, guard);
            if excess > 0. {
                self.spend_banger(owner, excess);
            }
        }
    }

    fn spend_banger(&mut self, owner: UnitId, mut amount: f64) {
        for turn in self.extra_turns.iter_mut().rev() {
            if turn.owner == owner {
                if let Some(credit) = &mut turn.elation {
                    turn::debit(&mut credit.banger.remaining, &mut amount);
                }
            }
        }
        for (id, balance, _) in &mut self.independents.bangers {
            if *id == owner {
                turn::debit(balance, &mut amount);
            }
        }
    }

    pub(in crate::engine) fn apply_banger_guards(
        &mut self,
        victim: UnitId,
        _action: EffectOrigin<'_>,
        mut damage: f64,
    ) -> Result<f64, String> {
        let target = &self.units[victim.index()];
        if !target.ally || !target.alive() {
            return Ok(damage);
        }
        let front = target.on_row(BattleRow::Front);
        for (&owner, guard) in &self.input.mechanics.banger_guards {
            let provider = &self.units[owner.index()];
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
            self.spend_banger(owner, cost);
            damage -= absorbed;
            trace!(
                self,
                "banger_absorbed",
                owner,
                Some(victim),
                Some(_action.label()),
                Some(absorbed),
                None
            );
            if damage == 0. {
                break;
            }
        }
        Ok(damage)
    }
}
