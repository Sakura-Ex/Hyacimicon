use super::*;
use crate::characters::elation::silver_wolf_999 as wolf;
use wolf::SilverWolf999;

mod barrage;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn wolf_kit(&self, actor: usize) -> Option<SilverWolf999> {
        let (i, kit) = self.input.mechanics.silver_wolf_999?;
        (i == actor).then_some(kit)
    }

    fn wolf_var(&self, actor: usize, key: &str) -> f64 {
        self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .unwrap_or_default()
    }

    pub(in crate::engine) fn wolf_score(&self, actor: usize) -> f64 {
        self.wolf_var(actor, wolf::SCORE)
    }

    pub(super) fn wolf_limit(&self, actor: usize, key: &str, amount: f64) -> f64 {
        if key == wolf::SCORE && self.wolf_kit(actor).is_some() {
            amount.clamp(
                0.,
                if self.elation_promoted(actor) {
                    360.
                } else {
                    300.
                },
            )
        } else {
            amount
        }
    }

    pub(in crate::engine) fn wolf_transformed(&self, actor: usize) -> bool {
        self.wolf_kit(actor).is_some() && self.wolf_var(actor, wolf::REMAIN) > 0.
    }

    pub(in crate::engine) fn wolf_weakness(&self, target: usize) -> bool {
        self.input
            .mechanics
            .silver_wolf_999
            .is_some_and(|(_, k)| k.rank >= 6)
            && !self.units[target].ally
    }

    pub(in crate::engine) fn wolf_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        let Some((i, kit)) = self.input.mechanics.silver_wolf_999 else {
            return 0.;
        };
        let unit = &self.units[actor];
        match stat {
            Attribute::CritDamage if actor == i && self.elation_promoted(i) => 0.4,
            Attribute::Elation if actor == i => {
                let speed = unit
                    .axis
                    .map_or(unit.unmodified_speed, |a| self.axes[a].speed);
                kit.speed_elation(speed)
            }
            Attribute::Vulnerability if !unit.ally && self.units[i].alive() => {
                kit.vulnerability(self.wolf_transformed(i))
            }
            Attribute::DamageBonus if !unit.ally && self.units[i].alive() => -kit.weaken,
            _ => 0.,
        }
    }

    pub(in crate::engine) fn wolf_allows(&self, actor: usize, action: &Action) -> bool {
        if self.wolf_kit(actor).is_none() {
            return true;
        }
        let active = self.wolf_transformed(actor);
        match action.id.as_str() {
            wolf::ULT => !active && self.wolf_score(actor) >= wolf::ULT_THRESHOLD,
            wolf::BASIC | wolf::SKILL => !active,
            wolf::ENHANCED_BASIC => active,
            _ => true,
        }
    }

    pub(in crate::engine) fn wolf_performance(
        &self,
        actor: usize,
        index: usize,
        mode: CastMode,
    ) -> Result<usize, String> {
        let actions = &self.units[actor].spec.actions;
        if mode == CastMode::Moment
            && actions[index].id == wolf::ELATION
            && self.wolf_transformed(actor)
        {
            return actions
                .iter()
                .position(|a| a.id == wolf::ENHANCED_ELATION)
                .ok_or_else(|| "missing enhanced Silver Wolf performance".into());
        }
        Ok(index)
    }

    pub(in crate::engine) fn wolf_cast(
        &mut self,
        actor: usize,
        action: &Action,
    ) -> Result<(), String> {
        if let Some(kit) = self.wolf_kit(actor) {
            if action.kind == ActionKind::Elation {
                let effects = kit.on_elation(self.elation_points(actor));
                self.apply_effects(actor, &action.id, &effects)?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_punchlines(
        &mut self,
        _action: &str,
        amount: f64,
    ) -> Result<(), String> {
        if let Some((i, _)) = self.input.mechanics.silver_wolf_999 {
            if amount > 0. && self.units[i].alive() {
                let next = finite(self.wolf_score(i) + amount, "hidden score")?;
                self.write_dynamic_value(i, i, wolf::SCORE, next)?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_banger(&mut self, i: usize, amount: f64) -> Result<(), String> {
        if let Some(kit) = self.wolf_kit(i) {
            if self.elation_promoted(i) && self.units[i].alive() {
                self.apply_effects(i, wolf::ELATION, &kit.on_banger(amount))?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_sp(
        &mut self,
        actor: usize,
        action: &str,
        spent: u8,
    ) -> Result<(), String> {
        if let Some((i, kit)) = self.input.mechanics.silver_wolf_999 {
            if self.units[i].alive() {
                let effects = kit.on_sp(spent, actor == i, self.wolf_transformed(i));
                self.apply_effects(i, action, &effects)?;
            }
        }
        Ok(())
    }

    pub(super) fn wolf_value(
        &mut self,
        i: usize,
        key: &str,
        old: f64,
        new: f64,
    ) -> Result<(), String> {
        let Some(kit) = self.wolf_kit(i) else {
            return Ok(());
        };
        if key == wolf::SCORE && old != new {
            self.units[i].modifiers.currency_wars_revision += 1;
            if new > old && self.units[i].alive() {
                let effects = kit.on_score(old, new, self.wolf_transformed(i));
                self.apply_effects(i, wolf::SCORE, &effects)?;
            }
        }
        if key == wolf::REMAIN && old == 0. && new > 0. && kit.rank >= 2 {
            self.wolf_extend(i);
        }
        Ok(())
    }

    pub(super) fn wolf_firewall(
        &mut self,
        source: usize,
        target: usize,
        action: &str,
    ) -> Result<(), String> {
        if !self.units[source].ally && self.units[target].ally {
            if let Some((i, kit)) = self.input.mechanics.silver_wolf_999 {
                self.apply_effects(i, action, &kit.firewall())?;
            }
        }
        Ok(())
    }

    fn wolf_extend(&mut self, i: usize) {
        for m in &mut self.units[i].modifiers.instances {
            if m.dot.is_some()
                || m.break_tick.is_some()
                || self
                    .input
                    .mechanics
                    .status_rules
                    .get(&m.state.id)
                    .is_some_and(|s| s.kind != StatusKind::Buff)
            {
                continue;
            }
            if let Some(left) = &mut m.state.remaining_ticks {
                *left = left.saturating_add(1);
            }
        }
    }
}
