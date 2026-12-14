//! 入场模板只在组装和召唤时查找，行动与选人走普通单位路径。
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn validate_memosprites(
        input: &Scenario,
        allies: &[CombatUnit<'_>],
    ) -> Result<(), String> {
        let m = &input.mechanics;
        for (id, rules) in &m.memosprite_inheritance {
            if !m.memosprites.iter().any(|s| s.unit.id == *id) {
                return Err(format!("unknown memosprite {id:?} in inheritance"));
            }
            for (i, rule) in rules.iter().enumerate() {
                if !rule.ratio.is_finite() || rule.ratio < 0.0 {
                    return Err(format!("invalid inheritance ratio for memosprite {id}"));
                }
                if rules[..i].iter().any(|r| r.stat == rule.stat) {
                    return Err(format!(
                        "duplicate inheritance for memosprite {id} {:?}",
                        rule.stat
                    ));
                }
            }
        }
        if m.memosprites.is_empty() {
            return Ok(());
        }
        let mut ids: std::collections::HashSet<_> = input
            .allies
            .iter()
            .chain(input.waves.iter().flatten())
            .map(|u| &u.id)
            .chain(m.traditional_summons.iter().map(|s| &s.id))
            .chain(m.opening_battle_event.iter().map(|s| &s.id))
            .chain(m.starskiff.iter().map(|s| &s.id))
            .collect();
        for (i, sprite) in m.memosprites.iter().enumerate() {
            let u = &sprite.unit;
            let id = &u.id;
            if id.is_empty() || !ids.insert(id) {
                return Err(format!("invalid or duplicate memosprite ID: {id:?}"));
            }
            if input.allies.iter().filter(|a| a.id == sprite.owner).count() != 1 {
                return Err(format!("memosprite {id} needs a unique ally owner"));
            }
            if !has_finite_wait(DISTANCE, u.stats.speed)
                || !u.stats.max_hp.is_finite()
                || !(u.initial_hp > 0.0 && u.initial_hp <= u.stats.max_hp)
                || !u.max_energy.is_finite()
                || !(0.0..=u.max_energy).contains(&u.initial_energy)
            {
                return Err(format!("invalid memosprite resources or speed for {id}"));
            }
            if sprite.currency_wars.is_some() && m.currency_wars.is_empty() {
                return Err(format!("memosprite {id} must match the battle damage mode"));
            }
            if let BattlePosition::Line { row, .. } = sprite.position {
                if allies.iter().any(|a| a.position == Some(sprite.position))
                    || m.memosprites[..i]
                        .iter()
                        .any(|s| s.position == sprite.position)
                    || sprite.currency_wars.as_ref().is_some_and(|p| p.row != row)
                {
                    return Err(format!("conflicting memosprite position for {id}"));
                }
            }
        }
        Ok(())
    }

    fn sprite_on_field(&self, id: &str) -> Option<usize> {
        self.field
            .side(true)
            .iter()
            .copied()
            .find(|&i| self.units[i].spec.id == id)
    }

    pub(in crate::engine) fn summon_memosprite(
        &mut self,
        owner: usize,
        id: &str,
    ) -> Result<(), String> {
        let m = &self.input.mechanics;
        let (template, sprite) = m
            .memosprites
            .iter()
            .enumerate()
            .find(|(_, s)| s.unit.id == id)
            .ok_or_else(|| format!("unknown memosprite {id:?}"))?;
        if owner >= self.input.allies.len() || self.units[owner].spec.id != sprite.owner {
            return Err(format!("invalid owner for memosprite {id}"));
        }
        if !self.units[owner].alive() || self.sprite_on_field(id).is_some() {
            return Ok(());
        }
        let mut unit = CombatUnit::new(&sprite.unit, true, sprite.position, m);
        if let Some(rules) = m.memosprite_inheritance.get(id) {
            let mut values = Vec::with_capacity(rules.len());
            for rule in rules.iter().filter(|rule| rule.ratio > 0.0) {
                let stat = match rule.stat {
                    InheritedStat::Attack => Attribute::Attack,
                    InheritedStat::Defense => Attribute::Defense,
                };
                let value = match rule.mode {
                    InheritanceMode::Snapshot => InheritedValue::Snapshot(finite(
                        self.total(owner, stat)? * rule.ratio,
                        "memosprite inheritance",
                    )?),
                    InheritanceMode::Dynamic => InheritedValue::Dynamic {
                        owner,
                        ratio: rule.ratio,
                    },
                };
                values.push((stat, value));
            }
            unit.modifiers.set_inheritance(values);
        }
        let actor = self.enter_unit(unit);
        self.formula.register_memosprite(actor, template);
        trace!(
            self,
            "memosprite_enter",
            actor,
            Some(owner),
            None,
            None,
            None
        );
        Ok(())
    }

    pub(in crate::engine) fn dismiss_memosprite(
        &mut self,
        actor: usize,
        id: &str,
    ) -> Result<(), String> {
        let sprite = self
            .input
            .mechanics
            .memosprites
            .iter()
            .find(|s| s.unit.id == id)
            .ok_or_else(|| format!("unknown memosprite {id:?}"))?;
        let active = self.sprite_on_field(id);
        if active != Some(actor)
            && (actor >= self.input.allies.len() || self.units[actor].spec.id != sprite.owner)
        {
            return Err(format!("invalid dismissal for memosprite {id}"));
        }
        if let Some(i) = active.filter(|&i| self.units[i].alive()) {
            self.retire_memosprite(i);
        }
        Ok(())
    }

    /// 等即时复活、击杀与亡语登记完成后再释放站位。
    pub(in crate::engine) fn retire_after_death(&mut self, actor: usize) {
        let id = self.units[actor].spec.id;
        for sprite in &self.input.mechanics.memosprites {
            if sprite.unit.id == id {
                if self.units[actor].position.is_some() {
                    self.retire_memosprite(actor);
                }
                return;
            }
            if actor < self.input.allies.len()
                && sprite.dismiss_on_owner_death
                && sprite.owner == id
            {
                if let Some(i) = self
                    .sprite_on_field(&sprite.unit.id)
                    .filter(|&i| self.units[i].alive())
                {
                    self.retire_memosprite(i);
                }
            }
        }
    }
}
