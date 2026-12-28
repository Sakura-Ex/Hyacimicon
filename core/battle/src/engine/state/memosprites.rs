//! 入场模板只在组装和召唤时查找，行动与选人走普通单位路径。
use super::*;

/// 主人固定为初始友方，在单位数组中一定排在忆灵之前。
#[derive(Clone)]
pub(super) struct HpInheritance {
    owner: UnitId,
    pub(super) sprite: UnitId,
    ratio: f64,
}

impl InheritedStat {
    /// 生命上限、元素和货币战争面板分别由对应模块维护。
    fn attribute(self) -> Option<Attribute> {
        Some(match self {
            Self::MaxHp | Self::MaxEnergy | Self::CurrencyWars(_) => return None,
            Self::ElementDamageBonus(_) | Self::ElementResistance(_) => return None,
            Self::Speed => Attribute::Speed,
            Self::Attack => Attribute::Attack,
            Self::Defense => Attribute::Defense,
            Self::CritRate => Attribute::CritRate,
            Self::CritDamage => Attribute::CritDamage,
            Self::DamageBonus => Attribute::DamageBonus,
            Self::HealingBonus => Attribute::HealingBonus,
            Self::EnergyRegenRate => Attribute::EnergyRegenRate,
            Self::BreakEffect => Attribute::BreakEffect,
            Self::Taunt => Attribute::Taunt,
            Self::DefenseReduction => Attribute::DefenseReduction,
            Self::DefenseIgnore => Attribute::DefenseIgnore,
            Self::Resistance => Attribute::Resistance,
            Self::ResistancePenetration => Attribute::ResistancePenetration,
            Self::Vulnerability => Attribute::Vulnerability,
            Self::DamageReduction => Attribute::DamageReduction,
            Self::IndependentMultiplier => Attribute::IndependentMultiplier,
            Self::IncomingHealingBonus => Attribute::IncomingHealingBonus,
            Self::ShieldBonus => Attribute::ShieldBonus,
            Self::EffectHit => Attribute::EffectHit,
            Self::EffectRes => Attribute::EffectRes,
            Self::ControlRes => Attribute::ControlRes,
            Self::BreakEfficiency => Attribute::BreakEfficiency,
            Self::SuperBreakBonus => Attribute::SuperBreakBonus,
            Self::BreakVulnerability => Attribute::BreakVulnerability,
        })
    }
}

impl HpInheritance {
    fn refresh(&self, units: &mut [CombatUnit<'_>]) -> Result<(), String> {
        let base = units[self.sprite.index()].spec.stats.max_hp
            + units[self.owner.index()].health.max_hp * self.ratio;
        units[self.sprite.index()].hp_basis = base;
        units[self.sprite.index()].refresh_hp_limits()?;
        self.sync_ratio(units);
        Ok(())
    }

    fn sync_ratio(&self, units: &mut [CombatUnit<'_>]) {
        if units[self.sprite.index()].position != Some(BattlePosition::Beyond) {
            return;
        }
        let owner = &units[self.owner.index()];
        let fraction = owner.hp / owner.health.max_hp;
        let sprite = &mut units[self.sprite.index()];
        // Keep the link alive through prevention and revival. Owner death handles dismissal.
        let hp = if fraction == 0. {
            1.
        } else {
            fraction * sprite.health.max_hp
        };
        sprite.hp = hp.min(sprite.health.recoverable_hp_cap);
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn sync_sprite_hp(&mut self, owner: UnitId) {
        for link in &self.hp_inheritance {
            if link.owner == owner {
                link.sync_ratio(&mut self.units);
            }
        }
    }

    pub(in crate::engine) fn refresh_modified_hp(&mut self, actor: UnitId) -> Result<(), String> {
        if self.awaiting_mirror(actor) {
            return Ok(());
        }
        if let Some(link) = self.hp_inheritance.iter().find(|link| link.sprite == actor) {
            return link.refresh(&mut self.units);
        }
        self.refresh_shared_limits(actor)?;
        if self.has_team_hp_conversion {
            return self.sync_inherited_hp();
        }
        for link in &self.hp_inheritance {
            if link.owner == actor && !self.awaiting_mirror(link.sprite) {
                link.refresh(&mut self.units)?;
            }
        }
        Ok(())
    }

    fn sync_team_hp(&mut self) -> Result<(), String> {
        let total: f64 = self
            .input
            .participants()
            .map(|(i, _)| self.units[i].health.max_hp - self.units[i].converted_hp)
            .sum();
        for (i, _) in self.input.participants() {
            let unit = &mut self.units[i];
            let converted = total * unit.modifiers.delta(Property::TeamMaxHpConversion)?;
            if unit.converted_hp != converted {
                unit.converted_hp = converted;
                unit.refresh_hp_limits()?;
            }
        }
        Ok(())
    }

    /// 同次事件里主人和忆灵的状态可能一起到期。双方移除完成后再截断忆灵血量。
    pub(in crate::engine) fn refresh_expired_hp(&mut self, actor: UnitId) -> Result<(), String> {
        if self.awaiting_mirror(actor)
            || self.hp_inheritance.iter().any(|link| link.sprite == actor)
        {
            return Ok(());
        }
        self.refresh_shared_limits(actor)
    }

    // 主体和部位的状态都可改变韧性上限，生命读数统一取主体。
    fn refresh_shared_limits(&mut self, actor: UnitId) -> Result<(), String> {
        self.units[actor.index()].refresh_hp_limits()?;
        self.sync_shared_hp(self.hp_recipient(actor));
        Ok(())
    }

    pub(in crate::engine) fn sync_inherited_hp(&mut self) -> Result<(), String> {
        if self.has_team_hp_conversion {
            self.sync_team_hp()?;
        }
        for link in &self.hp_inheritance {
            if !self.awaiting_mirror(link.sprite) {
                link.refresh(&mut self.units)?;
            }
        }
        self.refresh_ordered()?;
        Ok(())
    }

    /// 元素面板在战斗期间固定。仅配置了元素继承的场景需要复制并合成面板。
    pub(super) fn prepare_memosprites(
        input: &'a Scenario,
        allies: &[CombatUnit<'_>],
    ) -> Result<std::borrow::Cow<'a, ElementProfiles>, String> {
        let m = &input.mechanics;
        Self::validate_status_links(m)?;
        for id in m
            .supply_only_memosprites
            .iter()
            .chain(m.memosprite_lethal_guards.keys())
        {
            if !m.memosprites.iter().any(|s| s.unit.id == *id) {
                return Err(format!("unknown memosprite {id:?} in HP rules"));
            }
        }
        if m.memosprite_lethal_guards
            .values()
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            return Err("invalid memosprite lethal guard ratio".into());
        }
        for (id, rule) in &m.breath_sequences {
            let sprite = m
                .memosprites
                .iter()
                .find(|s| &s.unit.id == id)
                .ok_or_else(|| format!("unknown memosprite {id:?} in breath sequence"))?;
            if !(rule.cost_fraction > 0. && rule.cost_fraction <= 1.)
                || rule.breath == rule.finish
                || rule.limit == 0
            {
                return Err(format!("invalid breath sequence for {id:?}"));
            }
            // 选招只读已校验的资源，布局错误应在建场时报告。
            for field in [rule.ardor, rule.turns] {
                let key = field.registered_key(m.variable_keys.get(&sprite.owner))?;
                if !m
                    .dynamic_values
                    .get(&sprite.owner)
                    .is_some_and(|values| values.contains_key(key))
                {
                    return Err(format!("invalid breath sequence for {id:?}"));
                }
            }
            for (key, kind) in [
                (&rule.breath, ActionKind::Skill),
                (&rule.claw, ActionKind::Basic),
                (&rule.finish, ActionKind::Skill),
            ] {
                let mut actions = sprite.unit.actions.iter().filter(|a| a.id == *key);
                if !actions.next().is_some_and(|a| {
                    a.kind == kind
                        && a.sp_cost == 0
                        && a.energy_cost == 0.
                        && a.sp_gain == 0
                        && a.energy_gain == 0.
                }) || actions.next().is_some()
                {
                    return Err(format!(
                        "expected unique cost-free breath action {id:?}/{key:?}"
                    ));
                }
            }
        }
        let mut profiles = std::borrow::Cow::Borrowed(&m.element_profiles);
        for (id, rules) in &m.memosprite_inheritance {
            if !m.memosprites.iter().any(|s| s.unit.id == *id) {
                return Err(format!("unknown memosprite {id:?} in inheritance"));
            }
            for (i, rule) in rules.iter().enumerate() {
                if matches!(rule.stat, InheritedStat::CurrencyWars(_)) && m.currency_wars.is_empty()
                {
                    return Err(format!(
                        "memosprite {id} inheritance requires currency_wars panels"
                    ));
                }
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
            return Ok(profiles);
        }
        for (i, sprite) in m.memosprites.iter().enumerate() {
            let u = &sprite.unit;
            let id = u.id;
            let owner = input
                .allies
                .get(sprite.owner.index())
                .ok_or_else(|| format!("memosprite {id} needs an ally owner"))?;
            let mut max_energy = u.max_energy;
            if let Some(rules) = m.memosprite_inheritance.get(&id) {
                for rule in rules {
                    let element = match rule.stat {
                        InheritedStat::MaxEnergy => {
                            max_energy += owner.max_energy * rule.ratio;
                            continue;
                        }
                        InheritedStat::ElementDamageBonus(e)
                        | InheritedStat::ElementResistance(e) => e,
                        _ => continue,
                    };
                    let owner = m.element_profiles.get(&sprite.owner).ok_or_else(|| {
                        format!("missing element profile for owner {}", sprite.owner)
                    })?;
                    let target = profiles
                        .to_mut()
                        .get_mut(&id)
                        .ok_or_else(|| format!("missing element profile for memosprite {id}"))?;
                    let (source, dest) =
                        if matches!(rule.stat, InheritedStat::ElementDamageBonus(_)) {
                            (&owner.damage_bonus, &mut target.damage_bonus)
                        } else {
                            (&owner.resistance, &mut target.resistance)
                        };
                    let source = source.get(&element).ok_or_else(|| {
                        format!("missing {:?} for owner {}", rule.stat, sprite.owner)
                    })?;
                    let dest = dest
                        .get_mut(&element)
                        .ok_or_else(|| format!("missing {:?} for memosprite {id}", rule.stat))?;
                    *dest = finite(*dest + source * rule.ratio, "inherited element value")?;
                }
            }
            let inherited_only = u.stats.max_hp == 0.
                && u.initial_hp == 0.
                && m.memosprite_inheritance.get(&id).is_some_and(|rules| {
                    rules
                        .iter()
                        .any(|rule| rule.stat == InheritedStat::MaxHp && rule.ratio > 0.)
                });
            let fixed_zero_speed = u.stats.speed == 0. && m.inactive_turns.contains(&id);
            if !(fixed_zero_speed || has_finite_wait(DISTANCE, u.stats.speed))
                || !u.stats.max_hp.is_finite()
                || !(inherited_only || (u.initial_hp > 0.0 && u.initial_hp <= u.stats.max_hp))
                || !valid_initial_energy(u, max_energy)
            {
                return Err(format!("invalid memosprite resources or speed for {id}"));
            }
            validate_action_energy(u.id, &u.actions)?;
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
        Ok(profiles)
    }

    fn sprite_on_field(&self, id: UnitId) -> Option<UnitId> {
        self.field
            .side(true)
            .iter()
            .copied()
            .find(|&i| self.units[i.index()].spec.rule_id == id)
    }

    pub(in crate::engine) fn owned_memosprite(&self, actor: UnitId) -> Option<UnitId> {
        self.owned_memosprites(actor).next()
    }

    /// 按声明顺序查找每只存活忆灵当前在场的实例，重召后沿用原声明的位置。
    pub(in crate::engine) fn owned_memosprites(
        &self,
        actor: UnitId,
    ) -> impl Iterator<Item = UnitId> + '_ {
        let owner = self.units[actor.index()].spec.rule_id;
        self.input
            .mechanics
            .memosprites
            .iter()
            .filter(move |s| s.owner == owner)
            .filter_map(|s| self.sprite_on_field(s.unit.id))
            .filter(|&i| self.units[i.index()].alive())
    }

    /// 按出手实例的声明查主人。治疗归属在主人零血待救援时仍然有效。
    pub(in crate::engine) fn declared_memosprite_owner(&self, actor: UnitId) -> Option<UnitId> {
        let id = self.units[actor.index()].spec.rule_id;
        self.input
            .mechanics
            .memosprites
            .iter()
            .find(|s| s.unit.id == id)
            .map(|s| s.owner)
    }

    /// 普通选人和联动要求主人当前存活。
    pub(in crate::engine) fn memosprite_owner(&self, actor: UnitId) -> Option<UnitId> {
        self.declared_memosprite_owner(actor)
            .filter(|owner| self.units[owner.index()].alive())
    }

    pub(in crate::engine) fn summon_memosprite(
        &mut self,
        owner: UnitId,
        id: UnitId,
    ) -> Result<(), String> {
        self.summon_memosprite_at_hp(owner, id, None)
    }

    /// 先继承生命上限，再应用召唤时的生命比例，避免入场引发额外的耗血或治疗。
    pub(in crate::engine) fn summon_memosprite_at_hp(
        &mut self,
        owner: UnitId,
        id: UnitId,
        fraction: Option<f64>,
    ) -> Result<(), String> {
        if fraction.is_some_and(|v| !(v > 0. && v <= 1.)) {
            return Err("invalid memosprite entry HP fraction".into());
        }
        let m = &self.input.mechanics;
        let (template, sprite) = m
            .memosprites
            .iter()
            .enumerate()
            .find(|(_, s)| s.unit.id == id)
            .ok_or_else(|| format!("unknown memosprite {id:?}"))?;
        if self.units[owner.index()].spec.rule_id != sprite.owner {
            return Err(format!("invalid owner for memosprite {id}"));
        }
        if !self.units[owner.index()].alive() || self.sprite_on_field(id).is_some() {
            return Ok(());
        }
        // 重召复用声明时绑定的动作表，生命、变量和监听次数按新实例初始化。
        let actions = self.units[id.index()].spec.actions.clone();
        let mut unit = CombatUnit::with_actions(&sprite.unit, true, sprite.position, m, actions);
        let mut hp_ratio = None;
        if let Some(rules) = m.memosprite_inheritance.get(&id) {
            let mut values = Vec::with_capacity(rules.len());
            for rule in rules.iter().filter(|rule| rule.ratio > 0.0) {
                if rule.stat == InheritedStat::MaxEnergy {
                    unit.spec.max_energy += self.units[owner.index()].spec.max_energy * rule.ratio;
                    continue;
                }
                if rule.stat == InheritedStat::MaxHp {
                    let initial = unit.health.initial_max_hp;
                    let maximum = finite(
                        initial + self.units[owner.index()].health.max_hp * rule.ratio,
                        "memosprite max HP",
                    )?;
                    if maximum <= 0. {
                        return Err(format!("nonpositive inherited max HP for {id}"));
                    }
                    unit.hp = if initial == 0. {
                        maximum
                    } else {
                        (unit.hp / initial) * maximum
                    };
                    unit.hp_basis = maximum;
                    unit.health.initial_max_hp = maximum;
                    unit.health.max_hp = maximum;
                    unit.health.recoverable_hp_cap = maximum;
                    if rule.mode == InheritanceMode::Dynamic {
                        hp_ratio = Some(rule.ratio);
                    }
                    continue;
                }
                let Some(stat) = rule.stat.attribute() else {
                    continue;
                };
                let value = match rule.mode {
                    InheritanceMode::Snapshot => InheritedValue::Snapshot(
                        self.inheritance_snapshot(owner, stat, rule.ratio)?,
                    ),
                    InheritanceMode::Dynamic => InheritedValue::Dynamic {
                        owner,
                        ratio: rule.ratio,
                    },
                };
                values.push((stat, value));
            }
            unit.modifiers.set_inheritance(values);
        }
        if let Some(ratio) = fraction {
            unit.hp = unit.health.max_hp * ratio;
        }
        let actor = self.enter_unit(unit);
        if let Some(ratio) = hp_ratio {
            self.hp_inheritance.push(HpInheritance {
                owner,
                sprite: actor,
                ratio,
            });
        }
        self.sync_sprite_hp(owner);
        self.character_sprite_enter(owner, actor);
        if self.units[actor.index()].modifiers.speed_dirty {
            self.speed_targets.push(actor);
        }
        // 链接回调可能收回并重召忆灵。先为本次实例固定入场面板，退场后仍可查询。
        self.formula.register_memosprite(
            actor,
            template,
            owner,
            &self.units,
            m.memosprite_inheritance.get(&id).map_or(&[], Vec::as_slice),
        )?;
        if !m.memosprite_status_links.is_empty() {
            self.bind_status_links(actor, owner)?;
            if self.units[actor.index()].position.is_none() {
                return Ok(());
            }
        }
        if self.units[actor.index()].modifiers.speed_dirty {
            self.sync_speeds()?;
        }
        trace!(
            self,
            "memosprite_enter",
            actor,
            Some(owner),
            None,
            None,
            None
        );
        let event = BattleEvent::MemospriteEnter;
        if self.listeners.observes(event) {
            self.dispatch_memosprite(event, actor, owner)?;
        }
        Ok(())
    }

    fn dispatch_memosprite(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        owner: UnitId,
    ) -> Result<(), String> {
        self.dispatch_event(
            event,
            Some(actor.into()),
            None,
            None,
            EventContext {
                source: Some(owner.into()),
                target: Some(actor),
                change: EventResult::None,
            },
        )
    }

    fn retire_memosprite(&mut self, actor: UnitId, owner_id: UnitId) -> Result<(), String> {
        self.remove_memosprite(actor)?;
        // 退场回调按解绑后的属性结算，共享状态撤销，复制状态保留。
        if !self.status_links.is_empty() {
            self.unbind_status_links(actor)?;
        }
        self.character_sprite_exit(actor)?;
        let event = BattleEvent::MemospriteExit;
        if self.listeners.observes(event) {
            self.dispatch_memosprite(event, actor, owner_id)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn dismiss_memosprite(
        &mut self,
        actor: UnitId,
        id: UnitId,
    ) -> Result<(), String> {
        let sprite = self
            .input
            .mechanics
            .memosprites
            .iter()
            .find(|s| s.unit.id == id)
            .ok_or_else(|| format!("unknown memosprite {id:?}"))?;
        let active = self.sprite_on_field(id);
        if active != Some(actor) && self.units[actor.index()].spec.rule_id != sprite.owner {
            return Err(format!("invalid dismissal for memosprite {id}"));
        }
        if let Some(i) = active.filter(|&i| self.units[i.index()].alive()) {
            self.retire_memosprite(i, sprite.owner)?;
        }
        Ok(())
    }

    /// 等即时复活、击杀与亡语登记完成后再释放站位。
    pub(in crate::engine) fn retire_after_death(&mut self, actor: UnitId) -> Result<(), String> {
        let id = self.units[actor.index()].spec.rule_id;
        for sprite in &self.input.mechanics.memosprites {
            if sprite.unit.id == id {
                if self.units[actor.index()].position.is_some() {
                    self.retire_memosprite(actor, sprite.owner)?;
                }
                return Ok(());
            }
            if sprite.dismiss_on_owner_death && sprite.owner == actor {
                if let Some(i) = self
                    .sprite_on_field(sprite.unit.id)
                    .filter(|&i| self.units[i.index()].alive())
                {
                    self.retire_memosprite(i, sprite.owner)?;
                }
            }
        }
        Ok(())
    }
}
