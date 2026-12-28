//! 主韧性条、击破状态和数值重置分别维护，手动效果与自然恢复共用事件。
use crate::engine::*;
use crate::model::ToughnessReset;

impl state::CombatUnit<'_> {
    pub(in crate::engine) fn team_toughness_locked(&self) -> Result<bool, String> {
        Ok(self.modifiers.delta(Property::TeamToughnessLock)? > 0.)
    }
    pub(in crate::engine) fn toughness_locked(&self) -> Result<bool, String> {
        Ok(self.modifiers.delta(Property::ToughnessLock)? > 0. || self.team_toughness_locked()?)
    }
    pub(in crate::engine) fn refresh_toughness_limit(&mut self) -> Result<(), String> {
        if let Some(base) = self.toughness_basis {
            let delta = self.modifiers.delta(Property::MaxToughnessFlat)?;
            let maximum = finite(base + delta, "modified max toughness")?;
            if delta != 0. && maximum <= 0. {
                return Err("nonpositive modified max toughness".into());
            }
            let decreased = self.max_toughness.is_some_and(|old| maximum < old);
            self.max_toughness = Some(maximum);
            if decreased && maximum > 0. {
                self.toughness = self.toughness.min(maximum);
            }
        }
        Ok(())
    }
    fn gauge_limit(&self) -> Result<f64, String> {
        self.max_toughness
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("invalid max_toughness for {:?}", self.spec.rule_id))
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn validate_toughness_recovery(input: &Scenario) -> Result<(), String> {
        let mechanics = &input.mechanics;
        for (&id, &bars) in &mechanics.toughness_bars {
            if bars == 0 {
                return Err(format!("invalid toughness bars for {id:?}"));
            }
        }
        for id in mechanics.toughness_recovery.iter().chain(
            mechanics
                .toughness_bars
                .keys()
                .filter(|id| !mechanics.toughness_recovery.contains(id)),
        ) {
            let maximum =
                mechanics.max_toughness.get(id).copied().ok_or_else(|| {
                    format!("toughness recovery target {id:?} needs max_toughness")
                })?;
            if !maximum.is_finite() || maximum <= 0.0 {
                return Err(format!(
                    "toughness recovery target {id:?} max_toughness must be finite and positive"
                ));
            }
            let current = mechanics.toughness.get(id).copied().ok_or_else(|| {
                format!("toughness recovery target {id:?} needs initial toughness")
            })?;
            if !(0.0..=maximum).contains(&current) {
                return Err(format!(
                    "toughness recovery target {id:?} initial toughness must be between zero and its maximum"
                ));
            }
            let enemy = input
                .enemy(*id)
                .ok_or_else(|| format!("unknown enemy toughness recovery target {id:?}"))?;
            if enemy.stats.toughness_broken != (current == 0.) {
                return Err(format!(
                    "toughness recovery target {id:?} broken state conflicts with its initial gauge"
                ));
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn exit_break_state(&mut self, id: UnitId) -> Result<(), String> {
        let unit = &mut self.units[id.index()];
        if !unit.toughness_broken {
            return Ok(());
        }
        unit.toughness_broken = false;
        unit.exo = Default::default();
        self.dispatch(BattleEvent::BreakEnded, Some(id), None)
    }

    pub(in crate::engine) fn reset_toughness_bars(&mut self, id: UnitId) -> Result<(), String> {
        let u = &mut self.units[id.index()];
        u.gauge_limit()?;
        u.toughness_bars = self
            .input
            .mechanics
            .toughness_bars
            .get(&u.spec.rule_id)
            .copied()
            .unwrap_or(1);
        Ok(())
    }

    pub(in crate::engine) fn reset_toughness(
        &mut self,
        actor: UnitId,
        action: Option<EffectOrigin<'_>>,
        id: UnitId,
        value: &ToughnessReset,
        forbid_when_empty: bool,
        skip_team_lock: bool,
    ) -> Result<(), String> {
        let unit = &self.units[id.index()];
        if (forbid_when_empty && unit.toughness == 0.)
            || (!skip_team_lock && unit.team_toughness_locked()?)
        {
            return Ok(());
        }
        let max = unit.gauge_limit()?;
        let amount = match value {
            ToughnessReset::Full => max,
            ToughnessReset::Set(v) | ToughnessReset::Add(v) => {
                let current = unit.toughness;
                let amount = match action {
                    Some(action) => self.effect_value(actor, action, v)?,
                    None => self.evaluate(actor, v)?,
                };
                if !amount.is_finite() || amount < 0. {
                    return Err("invalid toughness reset amount".into());
                }
                if matches!(value, ToughnessReset::Add(_)) {
                    amount + current
                } else {
                    amount
                }
            }
        }
        .min(max);
        let unit = &mut self.units[id.index()];
        unit.toughness = amount;
        if amount > 0. {
            unit.toughness_bars = unit.toughness_bars.max(1);
        }
        self.notify_toughness_reset(id)
    }

    pub(in crate::engine) fn notify_toughness_reset(&mut self, id: UnitId) -> Result<(), String> {
        trace!(
            self,
            "toughness_recovered",
            id,
            Some(id),
            None,
            Some(self.units[id.index()].toughness),
            None
        );
        self.dispatch(BattleEvent::ToughnessRecovered, Some(id), None)
    }

    pub(in crate::engine) fn reduce_toughness_ratio(
        &mut self,
        id: UnitId,
        ratio: f64,
    ) -> Result<(), String> {
        if !(0.0..=1.).contains(&ratio) {
            return Err("invalid toughness reduction ratio".into());
        }
        let unit = &mut self.units[id.index()];
        unit.toughness = (unit.toughness - unit.gauge_limit()? * ratio).max(0.);
        Ok(())
    }

    /// 回合开始阶段结束后才恢复。退出通知中的转阶段、复活或重新击破会中止旧回合的回填。
    pub(in crate::engine) fn recover_toughness(&mut self, actor: UnitId) -> Result<(), String> {
        let unit = &self.units[actor.index()];
        if unit.ally
            || !unit.toughness_broken
            || !self
                .input
                .mechanics
                .toughness_recovery
                .contains(&unit.spec.rule_id)
            || unit.team_toughness_locked()?
        {
            return Ok(());
        }
        let life = self.damage_life(actor);
        self.exit_break_state(actor)?;
        if !life.is_current(self) || self.units[actor.index()].toughness_broken {
            return Ok(());
        }
        self.reset_toughness_bars(actor)?;
        self.reset_toughness(actor, None, actor, &ToughnessReset::Full, false, true)
    }
}
