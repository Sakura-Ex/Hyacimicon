//! 逐命中计算属性、暴击和伤害，再分派命中与死亡事件。
use crate::engine::*;

impl<F: DamageFormula> State<'_, F> {
    /// 将目标面板与当前状态合成同一个易伤乘区。
    fn target_vulnerability(&self, victim: usize, is_break: bool) -> Result<f64, String> {
        let defender = &self.units[victim];
        let extra = self
            .input
            .mechanics
            .support_costs
            .get(defender.spec.id)
            .map_or(0.0, |cost| cost.extra(defender.health.max_hp));
        let break_bonus = if is_break {
            defender.modifiers.delta(Property::BreakVulnerability)?
        } else {
            0.
        };
        let vulnerability = finite(
            defender.spec.stats.vulnerability
                + extra
                + defender.modifiers.delta(Property::Vulnerability)?
                + break_bonus,
            "combined vulnerability",
        )?;
        if vulnerability < -1.0 {
            return Err("combined vulnerability must be >= -1".into());
        }
        Ok(vulnerability)
    }

    /// 逐命中读取当前属性并结算伤害、护盾、生命和监听事件。
    pub(in crate::engine) fn damage_hits(
        &mut self,
        actor: usize,
        action: &str,
        base: f64,
        hits: u8,
        can_crit: bool,
        target: Target,
    ) -> Result<(), String> {
        let factor = if self.units[actor].ally && !self.is_opening_event(actor) {
            self.input.mechanics.ally_damage_factor
        } else {
            1.0
        };
        for _ in 0..hits {
            for victim in self.targets(actor, action, target)? {
                // An earlier recipient's callbacks can remove a later AoE target.
                if !self.units[victim].alive() {
                    continue;
                }
                if !factor.is_finite() || factor < 0.0 {
                    return Err("ally_damage_factor must be finite and non-negative".into());
                }
                self.record_attack_recipient(actor, victim);
                let mut attacker = self.attack_stats(actor, self.damage_element)?;
                if can_crit {
                    attacker.crit_rate = self.total(actor, Attribute::CritRate)?;
                }
                attacker.crit_damage = self.total(actor, Attribute::CritDamage)?;
                let (input, retention) =
                    self.hit_input(victim, base, &attacker, self.damage_element)?;
                let result = self.calculate_damage(HitContext {
                    actor,
                    victim,
                    action,
                    kind: HitKind::Attack(self.hit_attack_type(actor)),
                    basic: self.event_depth == 0
                        && self.attack_owner == Some(actor)
                        && self.current_action_kind == Some(ActionKind::Basic),
                    input,
                    retention,
                    factor,
                    crit_rate: can_crit.then_some(attacker.crit_rate),
                })?;
                self.resolve_hit(actor.into(), victim, action, result)?;
            }
        }
        Ok(())
    }

    fn record_attack_recipient(&mut self, actor: usize, victim: usize) {
        if self.attack_owner != Some(actor) {
            return;
        }
        if !self.attack_targets.contains(&victim) {
            self.attack_targets.push(victim);
            for status in &mut self.units[victim].modifiers.instances {
                if status.break_tick.as_ref().is_some_and(|tick| {
                    tick.element == Element::Quantum && tick.action != self.actions
                }) {
                    status.state.stacks =
                        (status.state.stacks + 1).min(status.definition.max_stacks);
                }
            }
        }
        if let Some(segment) = &mut self.attack_segment_targets {
            if self.units[actor].ally != self.units[victim].ally && !segment.contains(&victim) {
                segment.push(victim);
            }
        }
    }

    /// Compose the source panel for the specified element with active outgoing bonuses.
    fn attack_stats(&self, actor: usize, element: Option<Element>) -> Result<Stats, String> {
        let mut stats = self.units[actor].spec.stats.clone();
        stats.damage_bonus = self.total(actor, Attribute::DamageBonus)?;
        self.element_stats(stats, self.units[actor].spec.id, element)
    }
    pub(in crate::engine) fn element_stats(
        &self,
        mut stats: Stats,
        id: &str,
        element: Option<Element>,
    ) -> Result<Stats, String> {
        if let Some(element) = element {
            let source = self
                .input
                .mechanics
                .element_profiles
                .get(id)
                .ok_or("missing attack element panel")?;
            stats.damage_bonus = finite(
                stats.damage_bonus
                    + source
                        .damage_bonus
                        .get(&element)
                        .ok_or("missing element damage bonus")?,
                "element damage bonus",
            )?;
        }
        Ok(stats)
    }

    /// Combine source inputs with the target's state and retained damage factor.
    pub(in crate::engine) fn hit_input(
        &self,
        victim: usize,
        base: f64,
        attacker: &Stats,
        element: Option<Element>,
    ) -> Result<(math::DamageInput, f64), String> {
        let unit = &self.units[victim];
        let defender = &unit.spec;
        let resistance = match element {
            Some(element) => *self
                .input
                .mechanics
                .element_profiles
                .get(defender.id)
                .ok_or("missing defense element panel")?
                .resistance
                .get(&element)
                .ok_or("missing element resistance")?,
            None => defender.stats.resistance,
        };
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.level,
            defense: self.effective_defense(victim)?,
            defense_reduction: attacker.defense_reduction,
            defense_ignore: attacker.defense_ignore,
            resistance,
            resistance_penetration: attacker.resistance_penetration,
            damage_bonus: attacker.damage_bonus,
            vulnerability: self.target_vulnerability(victim, false)?,
            toughness_broken: unit.toughness_broken,
            damage_reduction: defender.stats.damage_reduction,
            independent_multiplier: attacker.independent_multiplier,
            crit_damage: attacker.crit_damage,
        };
        let retention = unit.modifiers.damage_retention(input.damage_reduction)?;
        Ok((input, retention))
    }

    /// Capture the source's base and outgoing damage panel on first application.
    pub(in crate::engine) fn capture_burn(
        &self,
        actor: usize,
        ratio: &crate::expression::Expression,
    ) -> Result<crate::modifiers::BurnSnapshot, String> {
        let ratio = self.evaluate(actor, ratio)?;
        if ratio < 0.0 {
            return Err("Burn ratio must be non-negative".into());
        }
        let base_per_stack = finite(
            self.scale(actor, Scale::Attack)? * ratio,
            "base Burn damage per stack",
        )?;
        if base_per_stack < 0.0 {
            return Err("base Burn damage per stack must be non-negative".into());
        }
        let mut attacker = self.attack_stats(actor, Some(Element::Fire))?;
        attacker.crit_damage = 0.0;
        Ok(crate::modifiers::BurnSnapshot {
            source: actor,
            base_per_stack,
            attacker,
        })
    }

    /// Tick Burns present on the unit at natural turn entry, before lifetime expiry.
    pub(in crate::engine) fn tick_burns(&mut self, victim: usize) -> Result<(), String> {
        let scheduled: Vec<_> = self.units[victim]
            .modifiers
            .instances
            .iter()
            .filter_map(|instance| {
                instance
                    .burn
                    .as_ref()
                    .map(|burn| (instance.state.id.clone(), burn.serial))
            })
            .collect();
        for (id, serial) in scheduled {
            if !self.units[victim].alive() {
                break;
            }
            let Some((_, _, burn)) = self.units[victim].modifiers.active_burn(serial) else {
                continue;
            };
            let source = burn.source;
            let previous_target = self.context_target.replace(victim);
            let before = self.dispatch_event(
                BattleEvent::BeforeBurnDamage,
                Some(victim.into()),
                Some(&id),
                None,
                EventContext {
                    source: Some(source.into()),
                    target: Some(victim),
                    change: EventResult::None,
                },
            );
            self.context_target = previous_target;
            before?;
            if !self.units[victim].alive() {
                break;
            }
            let Some((position, stacks, burn)) = self.units[victim].modifiers.active_burn(serial)
            else {
                continue;
            };
            let base = finite(
                burn.base_per_stack * f64::from(stacks),
                "stacked Burn damage",
            )?;
            let (input, retention) =
                self.hit_input(victim, base, &burn.attacker, Some(Element::Fire))?;
            let source = burn.source;
            let amount = self
                .calculate_damage(HitContext {
                    actor: source,
                    victim,
                    action: &id,
                    kind: HitKind::Attack(AttackType::Dot),
                    basic: false,
                    input,
                    retention,
                    factor: 1.0,
                    crit_rate: None,
                })?
                .amount;
            if let Some(burn) = &mut self.units[victim].modifiers.instances[position].burn {
                burn.ticked = true;
            }
            let previous_type = self.damage_attack_type.replace(AttackType::Dot);
            let result = self.resolve_hit(source.into(), victim, &id, DamageResult::plain(amount));
            self.damage_attack_type = previous_type;
            result?;
        }
        Ok(())
    }

    /// Apply damage and route hit and death callbacks using the current hit classification.
    pub(in crate::engine) fn resolve_hit(
        &mut self,
        actor: Source,
        victim: usize,
        action: &str,
        hit: DamageResult,
    ) -> Result<(), String> {
        let (report, broken) = self.apply_damage(
            HitKind::Attack(self.source_attack_type(actor)),
            actor,
            victim,
            action,
            hit,
        )?;
        let context = EventContext {
            source: Some(actor),
            target: Some(victim),
            change: EventResult::Damage(report),
        };
        let active_element = self.damage_element.take();
        let active_attack_type = self.damage_attack_type.take();
        let result = self.settle_hp_loss(victim, context, action, &broken);
        self.damage_element = active_element;
        self.damage_attack_type = active_attack_type;

        result
    }

    /// 击破和后续状态共用防御、抗性、易伤与货币战争击破增幅。
    pub(in crate::engine) fn break_amount(
        &mut self,
        actor: usize,
        victim: usize,
        action: &str,
        element: Element,
        base: f64,
        phase: super::BreakPhase,
    ) -> Result<f64, String> {
        use super::BreakPhase;
        let unit = &self.units[victim];
        let (kind, broken, retention) = match phase {
            BreakPhase::Initial => (HitKind::Break, true, 1.),
            BreakPhase::Periodic => (HitKind::Break, unit.toughness_broken, 1.),
            BreakPhase::Super => (
                HitKind::SuperBreak,
                true,
                unit.modifiers
                    .damage_retention(unit.spec.stats.damage_reduction)?,
            ),
        };
        let defense = self.effective_defense(victim)?;
        let vulnerability = self.target_vulnerability(victim, true)?;
        let target = &self.units[victim].spec;
        let attacker = self.units[actor].spec.stats;
        let defender = target.stats;
        let resistance = match self.input.mechanics.element_profiles.get(target.id) {
            Some(panel) => *panel
                .resistance
                .get(&element)
                .ok_or_else(|| format!("missing {} resistance for break target", element.name()))?,
            None => defender.resistance,
        };
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.level,
            defense,
            defense_reduction: attacker.defense_reduction,
            defense_ignore: attacker.defense_ignore,
            resistance,
            resistance_penetration: attacker.resistance_penetration,
            damage_bonus: 0.0,
            vulnerability,
            toughness_broken: broken,
            damage_reduction: 0.0,
            independent_multiplier: 1.0,
            crit_damage: 0.0,
        };
        let amount = self
            .calculate_damage(HitContext {
                actor,
                victim,
                action,
                kind,
                basic: false,
                input,
                retention,
                factor: 1.0,
                crit_rate: None,
            })?
            .amount;
        if amount < 0.0 {
            return Err("break damage must be non-negative".into());
        }
        Ok(amount)
    }

    /// 使用已计算的伤害扣盾和生命，返回同一次结算的数值与判定。
    pub(in crate::engine) fn apply_damage(
        &mut self,
        kind: HitKind,
        actor: Source,
        victim: usize,
        action: &str,
        hit: DamageResult,
    ) -> Result<(DamageReport, Vec<shield::Layer>), String> {
        let mut amount = hit.amount;
        if let Source::Unit(actor) = actor {
            // 初始我方角色占据单位表前段。敌人、召唤物和开场事件使用原倍率。
            let percentages = &self.input.mechanics.ally_damage_percent;

            if !percentages.is_empty() {
                if let Some(source) = percentages.get(actor) {
                    amount *= f64::from(source.dealt) / 100.0;
                }
                if let Some(target) = percentages.get(victim) {
                    amount *= f64::from(target.taken) / 100.0;
                }
                finite(amount, "unit damage")?;
            }
            self.record_independent_damage(actor, action, amount)?;
        }
        let target = &mut self.units[victim];
        let (absorbed, broken) = target.shields.absorb(amount);
        let hp_loss = (amount - absorbed).min(target.hp);
        target.hp -= hp_loss;
        let died = target.hp == 0.0;
        trace!(
            self,
            match kind {
                HitKind::Attack(_) => "damage",
                HitKind::Break => "break_damage",
                HitKind::SuperBreak => "super_break_damage",
            },
            actor,
            Some(victim),
            Some(action),
            Some(amount),
            Some(hit.critical)
        );
        trace!(
            self,
            "shield_absorbed",
            actor,
            Some(victim),
            Some(action),
            Some(absorbed),
            None
        );
        trace!(
            self,
            "hp_loss",
            actor,
            Some(victim),
            Some(action),
            Some(hp_loss),
            None
        );
        self.mark_reporter_hit(actor, victim, action)?;
        let attack_type = match kind {
            HitKind::Attack(kind) => Some((
                kind,
                actor
                    .unit()
                    .and_then(|i| self.regarded_hit_attack_type(i, kind)),
            )),
            HitKind::Break | HitKind::SuperBreak => None,
        };
        Ok((
            DamageReport {
                amount,
                absorbed,
                hp_loss,
                lethal: died,
                critical: hit.critical,
                lucky: hit.lucky_multiplier.is_some(),
                attack_type,
            },
            broken,
        ))
    }
}
