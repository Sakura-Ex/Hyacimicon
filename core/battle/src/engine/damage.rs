//! 逐命中计算属性、暴击和伤害，再分派命中与死亡事件。
use super::*;

impl State<'_> {
    /// 将目标面板与当前状态合成同一个易伤乘区。
    fn target_vulnerability(&self, victim: usize) -> Result<f64, String> {
        let defender = &self.units[victim];
        let vulnerability = finite(
            defender.spec.stats.vulnerability
                + defender.modifiers.delta(Property::Vulnerability)?,
            "combined vulnerability",
        )?;
        if vulnerability < -1.0 {
            return Err("combined vulnerability must be >= -1".into());
        }
        Ok(vulnerability)
    }

    /// 逐命中读取当前属性并结算伤害、护盾、生命和监听事件。
    pub(super) fn damage_hits(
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
        let valid_factor = factor.is_finite() && factor >= 0.0;
        for _ in 0..hits {
            for victim in self.targets(actor, action, target)? {
                // Earlier recipients can dispatch immediate damage. A
                // cached AoE target list is not proof this victim lives.
                if !self.units[victim].alive() {
                    continue;
                }
                // Validate only at a hit. A negative factor would grant shield.
                if !valid_factor {
                    return Err("ally_damage_factor must be finite and non-negative".into());
                }
                if self.attack_owner == Some(actor)
                    && !self.attack_targets_frozen
                    && !self.attack_targets.contains(&victim)
                {
                    self.attack_targets.push(victim);
                }
                // A prior hit's callbacks may have changed active properties.
                let mut attacker = self.units[actor].spec.stats.clone();
                attacker.crit_damage = finite(
                    attacker.crit_damage
                        + self.units[actor].modifiers.delta(Property::CritDamage)?,
                    "modified crit damage",
                )?;
                attacker.damage_bonus = finite(
                    attacker.damage_bonus
                        + self.units[actor].modifiers.delta(Property::DamageBonus)?,
                    "modified damage bonus",
                )?;
                let resistance = if let Some(element) = self.damage_element {
                    let profiles = &self.input.mechanics.element_profiles;
                    let source = profiles
                        .get(&self.units[actor].spec.id)
                        .ok_or("missing attack element panel")?;
                    let target = profiles
                        .get(&self.units[victim].spec.id)
                        .ok_or("missing defense element panel")?;
                    attacker.damage_bonus = finite(
                        attacker.damage_bonus
                            + source
                                .damage_bonus
                                .get(&element)
                                .ok_or("missing element damage bonus")?,
                        "element damage bonus",
                    )?;
                    *target
                        .resistance
                        .get(&element)
                        .ok_or("missing element resistance")?
                } else {
                    self.units[victim].spec.stats.resistance
                };
                let defense = self.effective_defense(victim)?;
                let critical =
                    self.roll_critical(actor, action, victim, can_crit, attacker.crit_rate)?;
                let defender = &self.units[victim].spec.stats;
                let amount = math::damage(
                    &math::DamageInput {
                        base_damage: base,
                        attacker_level: attacker.level,
                        defense,
                        defense_reduction: attacker.defense_reduction,
                        defense_ignore: attacker.defense_ignore,
                        resistance,
                        resistance_penetration: attacker.resistance_penetration,
                        damage_bonus: attacker.damage_bonus,
                        vulnerability: self.target_vulnerability(victim)?,
                        toughness_broken: defender.toughness_broken,
                        damage_reduction: defender.damage_reduction,
                        independent_multiplier: attacker.independent_multiplier,
                        crit_damage: attacker.crit_damage,
                    },
                    critical,
                )? * factor;
                finite(amount, "mode damage")?;
                let died_from_this_hit =
                    self.apply_damage("damage", actor, victim, action, amount, critical);
                // The active element belongs to this hit, not nested hits
                // dispatched by listeners. Such hits select their own panel.
                let hit_attack_type = self.hit_attack_type(actor);
                let active_element = self.damage_element.take();
                let active_attack_type = self.damage_attack_type.take();
                let prior_event_attack_type = self.event_attack_type.replace(hit_attack_type);
                let event_result: Result<(), String> = (|| {
                    self.dispatch(BattleEvent::Hit, Some(actor), Some(action))?;
                    if died_from_this_hit {
                        self.resolve_death(victim, action)?;
                    }
                    Ok(())
                })();
                self.damage_element = active_element;
                self.damage_attack_type = active_attack_type;
                self.event_attack_type = prior_event_attack_type;
                event_result?;
            }
        }
        Ok(())
    }

    /// 计算没有暴击的普通虚数击破，沿用已组装面板的防御、抗性和易伤项。
    pub(super) fn imaginary_break_amount(
        &self,
        actor: usize,
        victim: usize,
        max_toughness: f64,
        profile: ImaginaryBreakDamage,
    ) -> Result<f64, String> {
        let defense = self.effective_defense(victim)?;
        let vulnerability = self.target_vulnerability(victim)?;
        let victim = &self.units[victim].spec;
        for (name, value) in [
            ("level_multiplier", profile.level_multiplier),
            ("stance_unit", profile.stance_unit),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!(
                    "imaginary break {name} must be finite and positive"
                ));
            }
        }
        if !profile.break_effect.is_finite() || profile.break_effect < 0.0 {
            return Err("imaginary break break_effect must be finite and non-negative".into());
        }

        let base = finite(
            profile.level_multiplier
                * (0.5 * (2.0 + max_toughness / profile.stance_unit) / 4.0)
                * (1.0 + profile.break_effect),
            "imaginary break base damage",
        )?;
        let attacker = &self.units[actor].spec.stats;
        let defender = &victim.stats;
        let resistance = match self.input.mechanics.element_profiles.get(&victim.id) {
            Some(panel) => *panel
                .resistance
                .get(&Element::Imaginary)
                .ok_or("missing imaginary resistance for break target")?,
            None => defender.resistance,
        };
        let amount = math::damage(
            &math::DamageInput {
                base_damage: base,
                attacker_level: attacker.level,
                defense,
                defense_reduction: attacker.defense_reduction,
                defense_ignore: attacker.defense_ignore,
                resistance,
                resistance_penetration: attacker.resistance_penetration,
                damage_bonus: 0.0,
                vulnerability,
                toughness_broken: true,
                damage_reduction: 0.0,
                independent_multiplier: 1.0,
                crit_damage: 0.0,
            },
            false,
        )?;
        if amount < 0.0 {
            return Err("imaginary break damage must be non-negative".into());
        }
        Ok(amount)
    }

    /// 使用已计算的伤害扣盾和生命，返回目标是否因本次伤害倒下。
    pub(super) fn apply_damage(
        &mut self,
        _kind: &str,
        _actor: usize,
        victim: usize,
        _action: &str,
        amount: f64,
        _critical: bool,
    ) -> bool {
        let target = &mut self.units[victim];
        let absorbed = amount.min(target.shield);
        target.shield -= absorbed;
        let hp_loss = (amount - absorbed).min(target.hp);
        target.hp -= hp_loss;
        let died = target.hp == 0.0;
        trace!(
            self,
            _kind,
            _actor,
            Some(victim),
            Some(_action),
            Some(amount),
            Some(_critical)
        );
        trace!(
            self,
            "shield_absorbed",
            _actor,
            Some(victim),
            Some(_action),
            Some(absorbed),
            None
        );
        trace!(
            self,
            "hp_loss",
            _actor,
            Some(victim),
            Some(_action),
            Some(hp_loss),
            None
        );
        died
    }
}
