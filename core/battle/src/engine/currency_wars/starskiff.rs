//! The S2 fleet assist and its independently scheduled action.
use crate::engine::*;
const ACTION: &str = "starskiff_attack";

#[derive(Clone)]
pub(in crate::engine) struct StarskiffState {
    #[cfg(feature = "diagnostics")]
    axis: usize,
    members: Vec<usize>,
    damage_total: f64,
}

impl<F: DamageFormula> State<'_, F> {
    /// Place the event on the axis before any battle-start damage can accrue.
    pub(in crate::engine) fn spawn_starskiff(&mut self) -> Result<(), String> {
        let Some(config) = &self.input.mechanics.starskiff else {
            return Ok(());
        };
        let mechanics = &self.input.mechanics;
        let id = &config.id;
        if id.is_empty()
            || self
                .input
                .allies
                .iter()
                .chain(self.input.waves.iter().flatten())
                .any(|unit| unit.id == *id)
            || mechanics.traditional_summons.iter().any(|s| s.id == *id)
            || mechanics
                .opening_battle_event
                .as_ref()
                .is_some_and(|event| event.id == *id)
        {
            return Err(format!("invalid or duplicate starskiff ID: {id:?}"));
        }
        let speed = config.stats.speed;
        if !speed.is_finite() || speed <= 0.0 || !(DISTANCE / speed).is_finite() {
            return Err("starskiff needs positive speed and finite waiting AV".into());
        }
        for (name, value) in [
            ("fire_base_damage", config.fire_base_damage),
            ("true_damage_ratio", config.true_damage_ratio),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("starskiff {name} must be finite and non-negative"));
            }
        }
        if config.trait_level == 0 || config.members.is_empty() {
            return Err(
                "starskiff needs a positive trait level and at least one fleet member".into(),
            );
        }
        let mut members = Vec::with_capacity(config.members.len());
        for member in &config.members {
            let mut matches = self
                .input
                .allies
                .iter()
                .enumerate()
                .filter(|(_, ally)| ally.id == *member);
            let (index, _) = matches
                .next()
                .ok_or_else(|| format!("unknown starskiff fleet ally {member:?}"))?;
            if matches.next().is_some() || members.contains(&index) {
                return Err(format!(
                    "ambiguous or repeated starskiff fleet ally {member:?}"
                ));
            }
            members.push(index);
        }

        let (listener, _axis) = self.register_independent(
            id,
            speed,
            IndependentAction::Starskiff(StarskiffState {
                #[cfg(feature = "diagnostics")]
                axis: self.axes.len(),
                members,
                damage_total: 0.0,
            }),
        );
        self.listeners.register(listeners::Subscription::Damage(
            listener,
            |state, id, hit| state.record_starskiff_damage(id, hit),
        ));
        trace!(
            self,
            "starskiff_spawn",
            Source::Axis(_axis),
            None,
            None,
            Some(speed),
            None
        );
        Ok(())
    }

    /// Credit the current resolved amount to a member or its traditional summon.
    pub(in crate::engine) fn record_starskiff_damage(
        &mut self,
        id: IndependentId,
        hit: listeners::CalculatedDamage<'_>,
    ) -> Result<(), String> {
        let listeners::CalculatedDamage {
            actor,
            action: _action,
            amount,
            ..
        } = hit;
        let IndependentAction::Starskiff(event) = self.independents.get_mut(id) else {
            return Err("expected starskiff axis".into());
        };
        if amount <= 0.0 {
            return Ok(());
        }
        if !event.members.contains(&actor) {
            return Ok(());
        }
        let total = finite(event.damage_total + amount, "starskiff accumulated damage")?;
        event.damage_total = total;
        #[cfg(feature = "diagnostics")]
        let target = Source::Axis(event.axis);
        #[cfg(feature = "diagnostics")]
        self.emit(
            "starskiff_damage_accumulated",
            actor,
            Some(target),
            Some(_action.label()),
            Some(total),
            None,
        );
        Ok(())
    }

    /// 星槎由独立行动条发起，沿用统一的命中、扣盾、死亡与受击事件。
    pub(in crate::engine) fn act_starskiff(
        &mut self,
        id: IndependentId,
        axis: usize,
    ) -> Result<(), String> {
        let source = Source::Axis(axis);
        trace!(self, "starskiff_turn", source, None, None, None, None);
        self.record_resolution("starskiff", ACTION)?;
        self.actions += 1;
        self.dispatch_source(BattleEvent::ActionStart, source, ACTION.into())?;
        self.dispatch_source(BattleEvent::BeforeSkillUse, source, ACTION.into())?;
        trace!(self, "action", source, None, Some(ACTION), None, None);
        let IndependentAction::Starskiff(event) = self.independents.get_mut(id) else {
            return Err("expected starskiff axis".into());
        };
        let total = event.damage_total;
        let config = self
            .input
            .mechanics
            .starskiff
            .as_ref()
            .expect("scheduled starskiff");
        let split = if config.trait_level >= 2 {
            finite(total * config.true_damage_ratio, "starskiff extra damage")?
        } else {
            0.0
        };
        trace!(
            self,
            "starskiff_damage_snapshot",
            source,
            None,
            Some(ACTION),
            Some(total),
            None
        );
        trace!(
            self,
            "damage_element_fire",
            source,
            None,
            Some(ACTION),
            None,
            None
        );
        let fire = Some(Element::Fire);
        let attacker = self.element_stats(config.stats.clone(), &config.id, fire)?;
        let mut targets: Vec<_> = self
            .field
            .side(false)
            .iter()
            .copied()
            .filter(|&i| self.units[i].alive())
            .map(|i| (i, 0.))
            .collect();
        for (victim, original) in &mut targets {
            let victim = *victim;
            if !self.units[victim].alive() {
                continue;
            }
            // 火伤和后续分摊真伤属于同一次星槎攻击。
            if !self.before_being_attacked(source, victim, ACTION.into())? {
                continue;
            }
            let (input, retention) =
                self.hit_input(None, victim, config.fire_base_damage, &attacker, fire)?;
            let amount = math::damage_with_retention(&input, false, retention)?;
            *original = amount;
            self.resolve_hit(source, victim, ACTION.into(), DamageResult::plain(amount))?;
        }
        targets.retain(|&(i, _)| self.units[i].alive());
        if split > 0.0 && !targets.is_empty() {
            let amount = split / targets.len() as f64;
            self.damage_attack_type = Some(AttackType::TrueDamage);
            for &(victim, _) in &targets {
                if self.units[victim].alive() {
                    self.resolve_hit(source, victim, ACTION.into(), DamageResult::plain(amount))?;
                }
            }
            self.damage_attack_type = None;
        }
        self.dispatch_source(BattleEvent::AfterAttack, source, ACTION.into())?;
        if self.observes_received_attack() {
            for (victim, damage) in targets {
                if self.units[victim].alive() {
                    self.dispatch_received_attack(source, victim, ACTION.into(), damage)?;
                }
            }
        }
        let IndependentAction::Starskiff(event) = self.independents.get_mut(id) else {
            return Err("expected starskiff axis".into());
        };
        event.damage_total = 0.0;
        trace!(
            self,
            "starskiff_damage_reset",
            source,
            None,
            Some(ACTION),
            Some(0.0),
            None
        );
        self.dispatch_source(BattleEvent::ActionEnd, source, ACTION.into())?;
        trace!(self, "action_end", source, None, Some(ACTION), None, None);
        Ok(())
    }
}
