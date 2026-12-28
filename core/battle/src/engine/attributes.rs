//! 战斗属性沿当前生效的状态读取。只在匹配的动态贡献上追溯来源。
use super::operations::ValueContext;
use super::*;
use crate::expression::{
    Expression, FieldValue, TargetContextField, TargetHealthField, TargetValue, VariableRef,
};

struct Path<'a> {
    key: (UnitId, Attribute, Read),
    parent: Option<&'a Path<'a>>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 状态保留施加时的比例，缓存各持有者的基础速度，传递后按接收者白值计算。
    pub(super) fn prepare_speed(
        &mut self,
        recipient: UnitId,
        uses_base: bool,
    ) -> Result<(), String> {
        let id = self.owner_id(recipient);
        let unit = &mut self.units[recipient.index()];
        if unit.spec.stats.speed == 0. && self.input.mechanics.inactive_turns.contains(&id) {
            return Ok(());
        }
        if uses_base {
            let mechanics = &self.input.mechanics;
            unit.modifiers.base_speed = mechanics
                .base_speed
                .get(&id)
                .copied()
                .or_else(|| (!unit.ally).then_some(unit.spec.stats.speed))
                .or_else(|| {
                    mechanics
                        .memosprites
                        .iter()
                        .find(|sprite| sprite.unit.id == id)
                        .map(|sprite| sprite.unit.stats.speed)
                })
                .ok_or_else(|| format!("missing base_speed for {:?}", unit.spec.rule_id))?;
        }
        unit.modifiers.speed_dirty = true;
        if !self.speed_targets.contains(&recipient) {
            self.speed_targets.push(recipient);
        }
        Ok(())
    }

    /// 保留已走距离。跨单位实时转化可能依赖另一名角色的状态。
    pub(super) fn sync_speeds(&mut self) -> Result<(), String> {
        for summon in &mut self.summons {
            if summon.speed_links.is_empty() {
                continue;
            }
            let axis = &mut self.axes[summon.axis];
            let book = &self.units[axis.unit().index()].modifiers;
            let mut bonus = 0.;
            summon.speed_links.retain(|&(key, source)| {
                let Some(status) = book
                    .instances
                    .iter()
                    .find(|m| m.state.id == key && m.state.source == source && m.link.is_none())
                else {
                    return false;
                };
                for &(property, value) in &status.values {
                    if property == Property::SummonSpeedAddedRatio {
                        bonus += value * f64::from(status.state.stacks);
                    }
                }
                true
            });
            let speed = summon.base_speed * (1. + bonus);
            if speed <= 0. || !speed.is_finite() || !(DISTANCE / speed).is_finite() {
                return Err(format!("invalid modified speed for summon {:?}", axis.id));
            }
            axis.speed = speed;
        }
        for i in (0..self.speed_targets.len()).rev() {
            let actor = self.speed_targets[i];
            let book = &self.units[actor.index()].modifiers;
            let elation_speed = self.tracks_elation_speed(actor);
            if !elation_speed && !book.needs_speed_update() {
                continue;
            }
            if !elation_speed
                && book.speed_dirty
                && book.inherited(Attribute::Speed).is_none()
                && !book.instances.iter().any(|m| m.definition.tracks_speed())
            {
                self.speed_targets.swap_remove(i);
            }
            let speed = self.total(actor, Attribute::Speed)?;
            let Some(axis) = self.units[actor.index()].axis else {
                continue;
            };
            if self.axes[axis].dormant && self.units[actor.index()].spec.stats.speed == 0. {
                self.units[actor.index()].modifiers.speed_dirty = false;
                continue;
            }
            self.check_enemy_spawn_axis(actor, self.axes[axis].remaining, speed)?;
            if !speed.is_finite() || speed <= 0.0 || !(DISTANCE / speed).is_finite() {
                return Err(format!(
                    "invalid modified speed for {:?}",
                    self.units[actor.index()].spec.rule_id
                ));
            }
            self.axes[axis].speed = speed;
            if self.units[actor.index()]
                .modifiers
                .update_speed_steps(speed)
            {
                self.refresh_modified_hp(actor)?;
            }
        }
        Ok(())
    }

    /// 每次读取持有者当前的修饰器。刷新沿用同一份规则，移除后立即停止加成和分享。
    /// 来源面板包含常驻和结界增量，分享给本人时也只转化一次。
    fn field_attribute(
        &self,
        actor: UnitId,
        stat: Attribute,
        parent: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        if !self.units[actor.index()].ally {
            return Ok(0.);
        }
        let mut total = 0.;
        let Some(entries) = self.listeners.performers.fields.get(&stat) else {
            return Ok(0.);
        };
        for &(owner, field, share, rules) in entries {
            let source = &self.units[owner.index()];
            if !source.alive() || !source.modifiers.contains(field) {
                continue;
            }
            let bonus = |i| {
                rules.map_or(0., |rule| {
                    rule.bonus(
                        stat,
                        self.performer_panel(i, owner),
                        &self.performer_values(owner),
                    )
                })
            };
            let mut value = bonus(actor);
            if share != 0. {
                let source = self.character_attribute(owner, stat)
                    + self.shield_attribute(owner, stat)
                    + bonus(owner);
                value += share
                    * self.modified_attribute::<false>(owner, stat, Read::Total, parent, source)?;
            }
            total += value;
        }
        Ok(total)
    }

    /// 倍率只传递相对中性值的变化量，避免重复累加 1。
    fn inheritance_source(
        &self,
        owner: UnitId,
        stat: Attribute,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let value = self.attribute::<true>(owner, stat, Read::Total, path)?;
        Ok(match stat {
            Attribute::EnergyRegenRate | Attribute::IndependentMultiplier => value - 1.0,
            _ => value,
        })
    }

    pub(super) fn inheritance_snapshot(
        &self,
        owner: UnitId,
        stat: Attribute,
        ratio: f64,
    ) -> Result<f64, String> {
        finite(
            self.inheritance_source(owner, stat, None)? * ratio,
            "memosprite inheritance",
        )
    }

    pub(super) fn track_attribute_peak(
        &mut self,
        owner: UnitId,
        stat: Attribute,
    ) -> Result<(), String> {
        if self
            .attribute_peaks
            .iter()
            .any(|&(unit, attr, _)| unit == owner && attr == stat)
        {
            return Ok(());
        }
        let value = self.expression_attribute(owner, stat, Read::Total, None)?;
        self.attribute_peaks
            .push((owner, stat, finite(value, "initial attribute peak")?));
        Ok(())
    }

    /// 只观察已登记的实例与属性。一个父效果内的多次增减也会分别采样。
    pub(super) fn sync_attribute_peaks(&mut self) -> Result<(), String> {
        for i in 0..self.attribute_peaks.len() {
            let (owner, stat, peak) = self.attribute_peaks[i];
            if self.units[owner.index()].alive() {
                let value = self.expression_attribute(owner, stat, Read::Total, None)?;
                self.attribute_peaks[i].2 = peak.max(finite(value, "attribute peak")?);
            }
        }
        Ok(())
    }

    pub(super) fn total(&self, actor: UnitId, stat: Attribute) -> Result<f64, String> {
        self.attribute::<false>(actor, stat, Read::Total, None)
    }

    pub(super) fn evaluate(&self, owner: UnitId, value: &Expression) -> Result<f64, String> {
        ValueContext::Query(self).evaluate(owner, value)
    }

    /// 运行中的效果以施放者身份读取表达式。
    pub(super) fn effect_value(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        value: &Expression,
    ) -> Result<f64, String> {
        self.effect_values(actor, action).evaluate(actor, value)
    }

    // 玩法面板单独继承，仅在表达式读取时合并，避免忆灵重复继承。
    fn expression_attribute(
        &self,
        actor: UnitId,
        stat: Attribute,
        read: Read,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let value = self.attribute::<false>(actor, stat, read, path)?;
        if stat == Attribute::DamageReduction {
            let retention = self.formula.retention(actor);
            if retention != 1.0 {
                return Ok(1.0 - (1.0 - value) * retention);
            }
        }
        Ok(value)
    }

    /// 动态属性以施加者为求值单位，逐目标赋值以当前接收者为求值单位。
    /// 局部编号直接访问该单位的槽位。持久变量和临时变量借用表达式中的数字键，
    fn field_value(&self, owner: UnitId, field: FieldValue) -> Result<f64, String> {
        use FieldValue::*;
        let id = self.owner_id(owner);
        let side = self.units[owner.index()].ally;
        let mechanics = &self.input.mechanics;
        let base = match field {
            EnemyCount => {
                return Ok(self
                    .field
                    .side(!side)
                    .iter()
                    .filter(|&&i| self.units[i.index()].alive() && !self.is_opening_event(i))
                    .count() as f64)
            }
            ShieldedCharacters => {
                return Ok(self
                    .field
                    .side(side)
                    .iter()
                    .filter(|&&i| {
                        self.roster_position(i).is_some()
                            && self.units[i.index()].alive()
                            && self.shield_total(&self.units[i.index()]) > 0.
                    })
                    .count() as f64)
            }
            SkillPointCap => return Ok(f64::from(self.sp_max(self.side(owner)))),
            Banger => return Ok(self.banger(owner)),
            Punchlines => return Ok(self.punchlines()),
            ActionIdentity => return Ok(self.current_action_identity()),
            InMoment => return Ok(f64::from(self.independents.moment_damage.is_some())),
            PathCount(path) => return Ok(self.path_count(owner, path) as f64),
            AttributePeak(stat) => {
                return self
                    .attribute_peaks
                    .iter()
                    .find(|&&(unit, attr, _)| unit == owner && attr == stat)
                    .map(|&(_, _, peak)| peak)
                    .ok_or_else(|| format!("attribute peak not tracked for {owner} {stat:?}"))
            }
            BaseAttack => &mechanics.base_attack,
            BaseDefense => &mechanics.base_defense,
            BaseSpeed => &mechanics.base_speed,
        };
        base.get(&id)
            .copied()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("missing or invalid {field:?} for unit {id}"))
    }
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    pub(super) fn evaluate(&mut self, owner: UnitId, value: &Expression) -> Result<f64, String> {
        self.formula(owner, value, None)
    }

    /// 跨单位读取时先解析目标，再用同一个键查询目标的持久变量表。
    fn formula(
        &mut self,
        owner: UnitId,
        value: &Expression,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let health = self.units[owner.index()].health;
        value.evaluate_in(
            self,
            &|state, variable| match variable {
                VariableRef::Scoped(scope, id) => Ok(state.dynamic_scopes.get(owner, scope, id)),
                VariableRef::Local(id) => state.units[owner.index()].dynamic_values.get_local(id),
                VariableRef::Key(key) => {
                    Ok(state.units[owner.index()].dynamic_values.get(key).copied())
                }
            },
            &|state, stat, read| state.expression_attribute(owner, stat, read, path),
            Some(health),
            &|state, field| state.event.value(field, state.attack.snapshot.as_ref()),
            &|state, value| match value {
                TargetValue::Instance(target) => {
                    Ok((state.expression_target(owner, target)?.index() + 1) as f64)
                }
                TargetValue::Field(field) => state.field_value(owner, field),
                TargetValue::LuckyHitRate => {
                    let roster = state
                        .roster_position(owner)
                        .ok_or("lucky hit rate requires a currency wars panel")?;
                    let panel = state
                        .input
                        .mechanics
                        .currency_wars
                        .get(roster)
                        .ok_or("lucky hit rate requires a currency wars panel")?;
                    Ok(CurrencyWarsDamage::effective_panel(
                        panel,
                        &state.units[owner.index()].modifiers,
                    )?
                    .lucky_hit_rate)
                }
                TargetValue::ModifierGroupCount(group, side, row) => {
                    let ally = state.units[owner.index()].ally == (side == TargetSide::Friendly);
                    Ok(state
                        .field
                        .side(ally)
                        .iter()
                        .filter(|&&i| {
                            let unit = &state.units[i.index()];
                            unit.alive()
                                && unit.on_row(row)
                                && !state.is_opening_event(i)
                                && unit.modifiers.group(group).is_some()
                        })
                        .count() as f64)
                }
                TargetValue::TeamCount(summons_only) => {
                    let team = state.units[owner.index()].ally;
                    let units = state
                        .field
                        .side(team)
                        .iter()
                        .filter(|&&i| {
                            state.units[i.index()].alive()
                                && !state.is_opening_event(i)
                                && (!summons_only || state.memosprite_owner(i).is_some())
                        })
                        .count();
                    let axes = if summons_only {
                        state
                            .summons
                            .iter()
                            .filter(|s| {
                                let axis = &state.axes[s.axis];
                                state.units[axis.unit().index()].ally == team
                                    && axis.active(&state.units)
                            })
                            .count()
                    } else {
                        0
                    };
                    Ok((units + axes) as f64)
                }
                TargetValue::ShieldedAllyCount {
                    exclude_self,
                    front_only,
                } => Ok(state
                    .field
                    .side(state.units[owner.index()].ally)
                    .iter()
                    .filter(|&&i| {
                        (!exclude_self || i != owner)
                            && state.units[i.index()].alive()
                            && (!front_only || state.units[i.index()].on_row(BattleRow::Front))
                            && state.shield_total(&state.units[i.index()]) > 0.
                    })
                    .count() as f64),
                TargetValue::Variable(target, key, default) => {
                    let id = state.expression_target(owner, target)?;
                    let unit = &state.units[id.index()];
                    Ok(unit.dynamic_values.get(key).copied().unwrap_or(default))
                }
                TargetValue::Attribute(target, stat, read) => {
                    let id = state.expression_target(owner, target)?;
                    state.expression_attribute(id, stat, read, path)
                }
                TargetValue::Health(target, field) => {
                    let id = state.expression_target(owner, target)?;
                    let unit = &state.units[id.index()];
                    Ok(match field {
                        TargetHealthField::Shield => state.shield_total(unit),
                        TargetHealthField::Hp => unit.hp,
                        TargetHealthField::MaxHp => unit.health.max_hp,
                        TargetHealthField::RecoverableHpCap => unit.health.recoverable_hp_cap,
                        TargetHealthField::AccumulatedHpLoss => unit.health.accumulated_hp_loss,
                    })
                }
                TargetValue::MaxEnergy(target) => {
                    let id = state.expression_target(owner, target)?;
                    Ok(state.units[id.index()].spec.max_energy)
                }
                TargetValue::ModifierStacks(target, id) => {
                    let recipient = state.expression_target(owner, target)?;
                    let unit = &state.units[recipient.index()];
                    let Some(id) = state.modifier_index.resolve(id) else {
                        return Ok(0.);
                    };
                    Ok(unit
                        .modifiers
                        .instances
                        .iter()
                        .find(|m| m.state.id == id && m.state.source == owner && !m.shared())
                        .map_or(0., |m| f64::from(m.state.stacks)))
                }
                TargetValue::MaxUltimateResource(target) => {
                    let id = state.expression_target(owner, target)?;
                    let unit = &state.units[id.index()];
                    unit.ultimate_resource
                        .map(|b| b.current_maximum(unit, || state.elation_promoted(id)))
                        .ok_or_else(|| "target has no ultimate resource".to_owned())
                }
                TargetValue::UltimateResource(target) => {
                    let id = state.expression_target(owner, target)?;
                    let unit = &state.units[id.index()];
                    unit.ultimate_resource
                        .map(|balance| balance.amount(unit))
                        .ok_or_else(|| "target has no ultimate resource".to_owned())
                }
                TargetValue::TargetBanger(target) => {
                    let id = state.expression_target(owner, target)?;
                    Ok(state.banger(id))
                }
                TargetValue::Energy(target) => {
                    let id = state.expression_target(owner, target)?;
                    Ok(state.units[id.index()].energy)
                }
                TargetValue::WeaknessCount(target) => {
                    let i = state.expression_target(owner, target)?;
                    Ok(f64::from(state.weakness_count(i)))
                }
                TargetValue::ToughnessBars(target) => {
                    let id = state.expression_target(owner, target)?;
                    Ok(f64::from(state.units[id.index()].toughness_bars))
                }
                TargetValue::MaxToughness(target) => {
                    let i = state.expression_target(owner, target)?;
                    let unit = &state.units[i.index()];
                    state
                        .checked_gauge(i, unit.toughness, "target toughness")?
                        .ok_or_else(|| format!("missing max_toughness for {}", unit.spec.rule_id))
                }
                TargetValue::Toughness(target, ratio) => {
                    let i = state.expression_target(owner, target)?;
                    let unit = &state.units[i.index()];
                    if !ratio || unit.toughness == 0. {
                        return Ok(unit.toughness);
                    }
                    let max = state
                        .checked_gauge(i, unit.toughness, "target toughness")?
                        .ok_or_else(|| {
                            format!("missing max_toughness for {}", unit.spec.rule_id)
                        })?;
                    Ok(unit.toughness / max)
                }
                TargetValue::Context(field) => state.target_context_value(field),
            },
        )
    }

    /// 按表达式所属单位解析单个绑定目标，缺失或传入群体选择器时报错。
    pub(super) fn expression_target(
        &mut self,
        owner: UnitId,
        target: Target,
    ) -> Result<UnitId, String> {
        match target {
            Target::SelfUnit => Ok(owner),
            Target::AbilityTargetMemosprite => self
                .ability_target()?
                .and_then(|i| self.owned_memosprite(i))
                .ok_or_else(|| "missing ability target's living memosprite".into()),
            Target::OwnedMemosprite => self
                .owned_memosprite(owner)
                .ok_or_else(|| "missing living memosprite".into()),
            Target::MemospriteOwner => self
                .memosprite_owner(owner)
                .ok_or_else(|| "missing living memosprite owner".into()),
            Target::EventSource => self
                .event
                .source
                .and_then(Source::unit)
                .ok_or_else(|| "missing event source unit".into()),
            Target::EventTarget => self
                .event
                .target
                .ok_or_else(|| "missing event target".into()),
            Target::ActionCaster => self
                .action_caster()
                .ok_or_else(|| "missing action caster".into()),
            Target::AbilityTarget => self
                .ability_target()?
                .ok_or_else(|| "missing ability target".into()),
            Target::ContextTarget => self
                .target_context
                .target
                .ok_or_else(|| "missing context target".into()),
            _ => Err(format!("unsupported expression target {target:?}")),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn target_context_value(&self, field: TargetContextField) -> Result<f64, String> {
        let target = self.target_context.target.ok_or("missing context target")?;
        let frame = self.target_context.frame.ok_or("missing target context")?;
        Ok(match field {
            TargetContextField::TargetIndex => frame.target_index as f64,
            TargetContextField::HitIndex => frame.hit_index.ok_or("missing hit index")? as f64,
            TargetContextField::BounceIndex => {
                f64::from(frame.bounce.ok_or("missing bounce context")?.index)
            }
            TargetContextField::PreviousHits => {
                f64::from(frame.bounce.ok_or("missing bounce context")?.previous_hits)
            }
            TargetContextField::RepeatFactor => {
                frame.bounce.ok_or("missing bounce context")?.repeat_factor
            }
            TargetContextField::IsPrimary => {
                if target == frame.primary.ok_or("missing primary target")? {
                    1.0
                } else {
                    0.0
                }
            }
            TargetContextField::Distance => {
                let primary = frame.primary.ok_or("missing primary target for distance")?;
                match (frame.anchor, self.units[target.index()].position) {
                    (
                        Some(BattlePosition::Line { row, slot }),
                        Some(BattlePosition::Line {
                            row: other,
                            slot: dest,
                        }),
                    ) if row == other
                        && self.units[primary.index()].ally == self.units[target.index()].ally =>
                    {
                        slot.abs_diff(dest) as f64
                    }
                    _ => return Err("target distance requires positions in the same row".into()),
                }
            }
        })
    }

    fn attribute<const INHERITING: bool>(
        &self,
        actor: UnitId,
        stat: Attribute,
        read: Read,
        parent: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let unit = &self.units[actor.index()];
        let stats = unit.spec.stats;
        if stat == Attribute::Speed
            && stats.speed == 0.
            && self
                .input
                .mechanics
                .inactive_turns
                .contains(&unit.spec.rule_id)
        {
            return Ok(0.);
        }
        let base = match stat {
            Attribute::Speed => unit.unmodified_speed,
            Attribute::Attack => stats.attack,
            Attribute::Defense => stats.defense,
            Attribute::CritRate => stats.crit_rate,
            Attribute::CritDamage => stats.crit_damage,
            Attribute::Elation => 0.,
            Attribute::DamageBonus => stats.damage_bonus,
            Attribute::HealingBonus => stats.healing_bonus,
            Attribute::EnergyRegenRate => 1.0,
            Attribute::BreakEffect => unit.borrowed.as_ref().map_or(0., |b| b.break_effect),
            Attribute::BreakEfficiency => unit.borrowed.as_ref().map_or(0., |b| b.break_efficiency),
            Attribute::EffectHit
            | Attribute::EffectRes
            | Attribute::ControlRes
            | Attribute::SuperBreakBonus
            | Attribute::OutgoingVulnerability
            | Attribute::BreakVulnerability => 0.0,
            Attribute::Taunt => stats.taunt,
            Attribute::DefenseReduction => stats.defense_reduction,
            Attribute::DefenseIgnore => stats.defense_ignore,
            Attribute::Resistance => stats.resistance,
            Attribute::ResistancePenetration => stats.resistance_penetration,
            Attribute::Vulnerability => stats.vulnerability,
            Attribute::DamageReduction => stats.damage_reduction,
            Attribute::IndependentMultiplier => stats.independent_multiplier,
            Attribute::IncomingHealingBonus => stats.incoming_healing_bonus,
            Attribute::ShieldBonus => stats.shield_bonus,
        };
        let base = if self.bonus_mask & (1 << stat as u8) != 0 {
            base + self.character_attribute(actor, stat)
                + self.shield_attribute(actor, stat)
                + self.field_attribute(actor, stat, parent)?
        } else {
            // 保留与零加成相加后的浮点零符号。
            base + 0.
        };
        let value = self.modified_attribute::<INHERITING>(actor, stat, read, parent, base)?;
        if matches!(stat, Attribute::CritRate | Attribute::CritDamage) {
            if let Some(rule) = self.listeners.performers.critical.get(&actor) {
                return rule.adjust(stat, value, &self.performer_values(actor), &|| {
                    let crit = Attribute::CritRate;
                    let raw = stats.crit_rate
                        + self.character_attribute(actor, crit)
                        + self.shield_attribute(actor, crit);
                    self.modified_attribute::<INHERITING>(actor, crit, read, parent, raw)
                });
            }
        }
        if stat == Attribute::DamageReduction {
            let retained = unit.modifiers.damage_retention(value)?;
            if retained != 1.0 - value {
                return Ok(1.0 - retained);
            }
        }
        Ok(value)
    }

    pub(super) fn incoming_retention(&self, actor: UnitId) -> Result<f64, String> {
        if self.units[actor.index()].modifiers.reduction_disabled() {
            return Ok(1.0);
        }
        self.damage_retention(actor)
    }

    /// 结算时直接使用承伤倍率，避免很小的倍率经两次相减后丢失。
    pub(super) fn damage_retention(&self, actor: UnitId) -> Result<f64, String> {
        let unit = &self.units[actor.index()];
        let base = self.modified_attribute::<false>(
            actor,
            Attribute::DamageReduction,
            Read::Total,
            None,
            unit.spec.stats.damage_reduction,
        )?;
        unit.modifiers.damage_retention(base)
    }

    /// 元素面板替换基础抗性，通用抗性增减和继承仍然生效。
    pub(super) fn resistance(
        &self,
        actor: UnitId,
        base: f64,
        element: Option<Element>,
    ) -> Result<f64, String> {
        let base = self
            .weakness_override(actor)
            .map_or(base, |adjust| adjust(base));
        let value = self.modified_attribute::<false>(
            actor,
            Attribute::Resistance,
            Read::Total,
            None,
            base,
        )?;
        let modifiers = &self.units[actor.index()].modifiers;
        if let Some(element) = element {
            let value = finite(
                value + modifiers.delta(Property::ElementResistanceDelta(element))?,
                "element resistance",
            )?;
            let delta = modifiers.delta(Property::ResistanceDeltaIfDot(element))?;
            if delta != 0. && modifiers.has_dot(element) {
                return finite(value + delta, "resistance against DOT element");
            }
            return Ok(value);
        }
        Ok(value)
    }

    /// 百分比攻击加成共享同一白值。未单独提供时沿用单位模板。
    pub(super) fn base_attack_stat(&self, actor: UnitId) -> f64 {
        self.input
            .mechanics
            .base_attack
            .get(&self.owner_id(actor))
            .copied()
            .unwrap_or(self.units[actor.index()].spec.stats.attack)
    }

    #[inline]
    fn modified_attribute<const INHERITING: bool>(
        &self,
        actor: UnitId,
        stat: Attribute,
        read: Read,
        parent: Option<&Path<'_>>,
        base: f64,
    ) -> Result<f64, String> {
        if !self.units[actor.index()].modifiers.touches(stat) {
            return Ok(base);
        }
        self.apply_attribute_changes::<INHERITING>(actor, stat, read, parent, base)
    }

    fn apply_attribute_changes<const INHERITING: bool>(
        &self,
        actor: UnitId,
        stat: Attribute,
        read: Read,
        parent: Option<&Path<'_>>,
        base: f64,
    ) -> Result<f64, String> {
        let unit = &self.units[actor.index()];
        let key = (actor, stat, read);
        let mut ancestor = parent;
        let mut depth = 0;
        while let Some(step) = ancestor {
            if step.key == key {
                return Err(format!(
                    "cyclic attribute conversion on {} {stat:?}",
                    unit.spec.rule_id
                ));
            }
            depth += 1;
            if depth > 32 {
                return Err("attribute conversion chain exceeds 32 links".into());
            }
            ancestor = step.parent;
        }
        let path = Path { key, parent };
        // 继承计入忆灵基本区。主人按总值读取，共用转化路径以检测反向依赖。
        let mut delta = match unit.modifiers.inherited(stat) {
            Some(InheritedValue::Snapshot(value)) => *value,
            Some(InheritedValue::Dynamic { owner, ratio }) => {
                self.inheritance_source(*owner, stat, Some(&path))? * ratio
            }
            None => 0.0,
        };
        let mut defense_ratio = 0.0;
        for instance in &unit.modifiers.instances {
            if !instance.touches(stat) {
                continue;
            }
            if INHERITING
                && instance
                    .values
                    .iter()
                    .any(|&(p, v)| p == Property::ExcludeFromInheritance && v > 0.)
            {
                continue;
            }
            let stacks = f64::from(instance.state.stacks);
            for &(property, value) in &instance.values {
                if property.attribute() == Some(stat)
                    && !matches!(property, Property::Snapshot {layer, ..} if !layer.included(read))
                {
                    match property {
                        Property::AttackAddedRatio | Property::HitAttackAddedRatio => {
                            delta += self.base_attack_stat(actor) * value * stacks;
                        }
                        Property::VulnerabilityOnce => delta += value,
                        Property::VulnerabilityPerGroup { size } => {
                            delta += value * f64::from(instance.state.stacks / size);
                        }
                        Property::AttackBonusIfEffectHit { threshold_percent } => {
                            let hit = self.attribute::<INHERITING>(
                                actor,
                                Attribute::EffectHit,
                                Read::Total,
                                Some(&path),
                            )?;
                            if hit >= f64::from(threshold_percent) / 100. {
                                delta += self.base_attack_stat(actor) * value * stacks;
                            }
                        }
                        Property::ZeroDefense if value > 0. => return Ok(0.),
                        Property::DefenseAddedRatio => defense_ratio += value * stacks,
                        Property::CritDamageWhileShieldedBySource => {
                            let source = instance.state.source;
                            if self.units[source.index()].alive() && unit.shields.has_source(source)
                            {
                                delta += value * stacks;
                            }
                        }
                        Property::OverflowCritDamage => {
                            if read == Read::Basic {
                                continue;
                            }
                            let rate = self.attribute::<INHERITING>(
                                actor,
                                Attribute::CritRate,
                                Read::Basic,
                                Some(&path),
                            )?;
                            // 层数提高暴击率，溢出部分只转化一次。
                            delta += (rate - 1.).max(0.) * value;
                        }
                        Property::SpeedAddedRatio => {
                            delta += value * unit.modifiers.base_speed * stacks
                        }
                        Property::TauntRatio => delta += unit.spec.stats.taunt * value * stacks,
                        _ => delta += value * stacks,
                    }
                }
            }
            // 只有实时转化不进入施加时的快照列表。
            if instance.values.as_slice().len() == instance.definition.properties.len() {
                continue;
            }
            for change in &instance.definition.properties {
                let evaluator = match change.property {
                    Property::Conversion { target, layer }
                        if stat == target && layer.included(read) =>
                    {
                        instance.state.source
                    }
                    Property::HolderConversion(target) if stat == target && read == Read::Total => {
                        actor
                    }
                    _ => continue,
                };
                delta +=
                    ValueContext::Query(self).formula(evaluator, &change.value, Some(&path))?
                        * stacks;
            }
        }
        if stat == Attribute::Defense {
            return self.modified_defense(actor, base + delta, defense_ratio);
        }
        finite(base + delta, "modified attribute")
    }
}
