//! 属性查询使用实例已保存的贡献，实时绑定沿同一条依赖链追溯施加者或持有者。
use super::operations::ValueContext;
use super::resolution_batch::BatchEntries;
use super::*;
use crate::expression::{
    Expression, FieldValue, TargetContextField, TargetHealthField, VariableRef,
};
use crate::modifiers::{InheritanceSource, PropertyBinding};

#[cfg(all(test, feature = "diagnostics"))]
mod binding_tests;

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
        let mechanics = self.rules();
        let unit = &mut self.units[recipient];
        if unit.spec.stats.speed == 0. && mechanics.inactive_turns.contains(&id) {
            return Ok(());
        }
        if uses_base {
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

    pub(super) fn sync_speeds(&mut self) -> Result<(), String> {
        self.sync_modified_limits(Vec::new())
    }

    /// 保留已走距离，收集待校验的轴。返回是否跨过会改变生命上限的速度门槛。
    pub(super) fn update_speeds(
        &mut self,
        hp: &mut Vec<UnitId>,
        changed_axes: &mut Vec<usize>,
    ) -> Result<bool, String> {
        let mut crossed = false;
        for summon in &mut self.summons {
            if summon.speed_links.is_empty() {
                continue;
            }
            let axis = &mut self.axes[summon.axis];
            let book = &self.units[axis.unit()].modifiers;
            let mut bonus = 0.;
            summon.speed_links.retain(|&(key, source)| {
                let Some(status) = book
                    .instances
                    .iter()
                    .find(|m| m.is_from(key, source) && m.link.is_none())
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
            if !state::has_finite_wait(DISTANCE, speed) {
                return Err(format!("invalid modified speed for summon {:?}", axis.id));
            }
            axis.speed = speed;
        }
        for i in (0..self.speed_targets.len()).rev() {
            let actor = self.speed_targets[i];
            // 旧镜像已摘下，接收结果尚未确定。保留原轴和待更新标记。
            if self.pending_mirror(actor).is_some() {
                continue;
            }
            let unit = &self.units[actor];
            let book = &unit.modifiers;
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
            let Some(axis) = unit.axis else {
                continue;
            };
            if self.axes[axis].dormant && unit.spec.stats.speed == 0. {
                self.units[actor].modifiers.speed_dirty = false;
                continue;
            }
            if self.axes[axis].speed != speed {
                self.axes[axis].speed = speed;
                changed_axes.record_once(axis);
            }
            if self.units[actor].modifiers.update_speed_steps(speed) {
                hp.record_once(actor);
                crossed = true;
            }
        }
        Ok(crossed)
    }

    /// 同批的生命上限变化可能继续改变实时速度。排期只使用最终速度。
    pub(super) fn validate_speeds(&self, changed_axes: &[usize]) -> Result<(), String> {
        for &index in changed_axes {
            let axis = &self.axes[index];
            let actor = axis.unit();
            self.check_enemy_spawn_axis(actor, axis.remaining, axis.speed)?;
            if !state::has_finite_wait(DISTANCE, axis.speed) {
                return Err(format!(
                    "invalid modified speed for {:?}",
                    self.units[actor].spec.rule_id
                ));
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
        if !self.units[actor].ally {
            return Ok(0.);
        }
        let mut total = 0.;
        let Some(entries) = self.listeners.performers.fields.get(&stat) else {
            return Ok(0.);
        };
        for &(owner, field, share, rules) in entries {
            let source = &self.units[owner];
            if !source.alive() || !source.modifiers.contains(field) {
                continue;
            }
            let bonus = |i| {
                rules.map_or(0., |rule| {
                    rule.bonus(stat, self.performer_panel(i, owner), source)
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
    fn inherited_amount(
        &self,
        source: InheritanceSource,
        stat: Attribute,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let value = self.attribute::<true>(source.owner, stat, Read::Total, path)?;
        let amount = match stat {
            Attribute::EnergyRegenRate | Attribute::IndependentMultiplier => value - 1.0,
            _ => value,
        };
        Ok(amount * source.ratio)
    }

    pub(super) fn inheritance_snapshot(
        &self,
        source: InheritanceSource,
        stat: Attribute,
    ) -> Result<f64, String> {
        finite(
            self.inherited_amount(source, stat, None)?,
            "memosprite inheritance",
        )
    }

    fn attribute_peak(&self, owner: UnitId, stat: Attribute) -> Option<f64> {
        self.attribute_peaks
            .iter()
            .find(|&&(i, s, _)| i == owner && s == stat)
            .map(|&(_, _, peak)| peak)
    }

    pub(super) fn track_attribute_peak(
        &mut self,
        owner: UnitId,
        stat: Attribute,
    ) -> Result<(), String> {
        if self.attribute_peak(owner, stat).is_some() {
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
            if self.units[owner].alive() {
                let value = self.expression_attribute(owner, stat, Read::Total, None)?;
                self.attribute_peaks[i].2 = peak.max(finite(value, "attribute peak")?);
            }
        }
        Ok(())
    }

    pub(super) fn basic_speed(&self, actor: UnitId) -> Result<f64, String> {
        self.attribute::<false>(actor, Attribute::Speed, Read::Basic, None)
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

    fn field_value(&self, owner: UnitId, field: FieldValue) -> Result<f64, String> {
        use FieldValue::*;
        let id = self.owner_id(owner);
        let side = self.units[owner].ally;
        let mechanics = self.rules();
        let base = |value: Option<&f64>| {
            value
                .copied()
                .filter(|x| x.is_finite() && *x >= 0.)
                .ok_or_else(|| format!("missing or invalid {field:?} for unit {id}"))
        };
        Ok(match field {
            CurrentWave => (self.wave + 1) as f64,
            TotalWaves => self.input.waves.len() as f64,
            LivingCharacters => self
                .living_allies()
                .filter(|&i| self.is_participating_character(i))
                .count() as f64,
            EnemyCount => self
                .living_side(!side)
                .filter(|&i| !self.is_opening_event(i))
                .count() as f64,
            ShieldedCharacters => self
                .living_side(side)
                .filter(|&i| {
                    self.roster_position(i).is_some() && self.shield_total(&self.units[i]) > 0.
                })
                .count() as f64,
            SkillPointCap => f64::from(self.sp_max(self.side(owner))),
            Banger => self.banger(owner),
            Punchlines => self.punchlines(),
            ActionIdentity => self.current_action_identity(),
            InMoment => f64::from(self.independents.moment_damage.is_some()),
            PathCount(path) => self.path_count(owner, path) as f64,
            AttributePeak(stat) => self
                .attribute_peak(owner, stat)
                .ok_or_else(|| format!("attribute peak not tracked for {owner} {stat:?}"))?,
            BaseAttack => base(mechanics.base_attack.get(&id))?,
            BaseDefense => base(mechanics.base_defense.get(&id))?,
            BaseSpeed => base(mechanics.base_speed.get(&id))?,
        })
    }
}

impl<'a, F: DamageFormula> ValueContext<'_, 'a, F> {
    pub(super) fn evaluate(&mut self, owner: UnitId, value: &Expression) -> Result<f64, String> {
        self.formula(owner, value, None)
    }

    /// 动态属性以施加者为求值单位，逐目标赋值以当前接收者为求值单位。
    /// 局部编号直接访问该单位的槽位，持久变量和临时变量沿用表达式中的键和帧内槽号。
    fn formula(
        &mut self,
        owner: UnitId,
        value: &Expression,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        use Expression::{TargetEnergy, TargetHealth, TargetMaxEnergy, WeaknessCount, When};
        use VariableRef::*;
        let health = (!matches!(self, Self::Hit(..))).then(|| self.units[owner].health);
        value.evaluate_in(
            self,
            &|state, variable| match (state, variable) {
                (Self::Hit(..), Scoped(..)) => Ok(None),
                (Self::Hit(..), _) => Err("variables unavailable in hit bonus".into()),
                (_, Scoped(scope, id)) => Ok(state.dynamic_scopes.get(owner, scope, id)),
                (_, Local(id)) => state.units[owner].dynamic_values.get_local(id),
                (_, Key(key)) => Ok(state.units[owner].dynamic_values.get(key).copied()),
            },
            health.as_ref(),
            &|state, node| match (node, state) {
                (TargetHealth { target, field }, ctx) => {
                    let id = ctx.expression_target(owner, *target)?;
                    let unit = &ctx.units[id];
                    use TargetHealthField::*;
                    Ok(match field {
                        Hp => unit.hp,
                        MaxHp => unit.health.max_hp,
                        _ if matches!(ctx, Self::Hit(..)) => {
                            return Err("unsupported hit health field".into())
                        }
                        Shield => ctx.shield_total(unit),
                        RecoverableHpCap => unit.health.recoverable_hp_cap,
                        AccumulatedHpLoss => unit.health.accumulated_hp_loss,
                    })
                }
                (TargetEnergy { target }, ctx) => Ok(ctx.bound_unit(owner, *target)?.energy),
                (TargetMaxEnergy { target }, ctx) => {
                    Ok(ctx.bound_unit(owner, *target)?.spec.max_energy)
                }
                (WeaknessCount { target }, ctx) => {
                    let id = ctx.expression_target(owner, *target)?;
                    Ok(f64::from(ctx.weakness_count(id)))
                }
                (When { condition, value }, ctx @ Self::Hit(..)) => {
                    if ctx.condition(owner, condition)? {
                        ctx.evaluate(owner, value)
                    } else {
                        Ok(0.)
                    }
                }
                (_, Self::Hit(state, hit)) => hit.read(state, node),
                (_, ctx) => ctx.battle_value(owner, node, path),
            },
        )
    }

    fn bound_unit(
        &mut self,
        owner: UnitId,
        target: Target,
    ) -> Result<&state::CombatUnit<'a>, String> {
        let id = self.expression_target(owner, target)?;
        Ok(&self.units[id])
    }

    /// 跨单位读取时先解析目标，再用同一个键查询目标的持久变量表。
    fn battle_value(
        &mut self,
        owner: UnitId,
        node: &Expression,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        use Expression::*;
        Ok(match *node {
            Attribute { stat, read } => self.expression_attribute(owner, stat, read, path)?,
            Event { field } => self.event.value(field, self.attack.snapshot.as_ref())?,
            Instance { target } => (self.expression_target(owner, target)?.index() + 1) as f64,
            Field { field } => self.field_value(owner, field)?,
            LuckyHitRate => {
                let panel = self
                    .roster_position(owner)
                    .and_then(|i| self.rules().currency_wars.get(i))
                    .ok_or("lucky hit rate requires a currency wars panel")?;
                CurrencyWarsDamage::effective_panel(panel, &self.units[owner].modifiers)?
                    .lucky_hit_rate
            }
            ModifierGroupCount { group, side, row } => {
                let ally = self.units[owner].ally == (side == TargetSide::Friendly);
                self.living_side(ally)
                    .filter(|&i| {
                        let unit = &self.units[i];
                        unit.on_row(row)
                            && !self.is_opening_event(i)
                            && unit.modifiers.group(group).is_some()
                    })
                    .count() as f64
            }
            TeamCount { summons_only } => {
                let team = self.units[owner].ally;
                let units = self
                    .living_side(team)
                    .filter(|&i| !self.is_opening_event(i));
                if !summons_only {
                    return Ok(units.count() as f64);
                }
                let sprites = units
                    .filter(|&i| self.memosprite_owner(i).is_some())
                    .count();
                let axes = self
                    .summons
                    .iter()
                    .filter(|s| {
                        let axis = &self.axes[s.axis];
                        self.units[axis.unit()].ally == team && axis.active(&self.units)
                    })
                    .count();
                (sprites + axes) as f64
            }
            ShieldedAllyCount {
                exclude_self,
                front_only,
            } => self
                .living_side(self.units[owner].ally)
                .filter(|&i| {
                    let unit = &self.units[i];
                    (!exclude_self || i != owner)
                        && (!front_only || unit.on_row(BattleRow::Front))
                        && self.shield_total(unit) > 0.
                })
                .count() as f64,
            TargetVariable {
                target,
                ref key,
                default,
            } => {
                let unit = self.bound_unit(owner, target)?;
                unit.dynamic_values.get(key).copied().unwrap_or(default)
            }
            TargetAttribute { target, stat, read } => {
                let id = self.expression_target(owner, target)?;
                self.expression_attribute(id, stat, read, path)?
            }
            TargetSkillProperty {
                target,
                ref skill,
                property,
            } => {
                let actor = self.expression_target(owner, target)?;
                self.skill_property(actor, skill, property)?
            }
            ModifierDynamicValue {
                ref variable,
                default,
            } => {
                let (holder, index) = self.modifier_position(owner, variable)?;
                self.units[holder].modifiers.instances[index]
                    .dynamic_values
                    .get(&variable.key)
                    .copied()
                    .or(default)
                    .ok_or_else(|| {
                        format!(
                            "missing modifier variable {} on {}",
                            variable.key, variable.id
                        )
                    })?
            }
            ModifierStacks { target, ref id } => {
                let recipient = self.expression_target(owner, target)?;
                self.modifier_index
                    .resolve(id)
                    .and_then(|id| self.units[recipient].modifiers.stacks_from(id, owner))
                    .map_or(0., f64::from)
            }
            ModifierAggregate {
                target,
                ref id,
                source,
                operation,
            } => {
                use crate::expression::ModifierAggregation::*;
                let holder = self.expression_target(owner, target)?;
                let source = source
                    .map(|s| self.expression_target(owner, s))
                    .transpose()?;
                let book = &self.units[holder].modifiers;
                let instances = self
                    .modifier_index
                    .resolve(id)
                    .into_iter()
                    .flat_map(|kind| book.matching_states(kind, source));
                match operation {
                    SumStacks => instances.map(|m| f64::from(m.stacks)).sum(),
                    MaxStackLimit => instances
                        .map(|m| m.max_stacks)
                        .max()
                        .map(f64::from)
                        .ok_or_else(|| {
                            format!("missing modifier {id} for stack limit on {holder}")
                        })?,
                }
            }
            TargetMaxUltimateResource { target } | TargetUltimateResource { target } => {
                let id = self.expression_target(owner, target)?;
                let unit = &self.units[id];
                let balance = unit
                    .ultimate_resource
                    .ok_or("target has no ultimate resource")?;
                if matches!(node, TargetMaxUltimateResource { .. }) {
                    balance.current_maximum(unit, || self.elation_promoted(id))
                } else {
                    balance.amount(unit)
                }
            }
            TargetBanger { target } => {
                let id = self.expression_target(owner, target)?;
                self.banger(id)
            }
            TargetToughnessBars { target } => {
                f64::from(self.bound_unit(owner, target)?.toughness_bars)
            }
            TargetMaxToughness { target } | TargetToughness { target, .. } => {
                let id = self.expression_target(owner, target)?;
                let unit = &self.units[id];
                let maximum = || {
                    self.checked_gauge(id, unit.toughness, "target toughness")?
                        .ok_or_else(|| format!("missing max_toughness for {}", unit.spec.rule_id))
                };
                match node {
                    TargetMaxToughness { .. } => maximum()?,
                    TargetToughness { ratio: true, .. } if unit.toughness != 0. => {
                        unit.toughness / maximum()?
                    }
                    _ => unit.toughness,
                }
            }
            TargetContext { field } => self.target_context_value(field)?,
            _ => return Err("hit expression requires hit context".into()),
        })
    }

    /// 按来源和持有者定位唯一非共享实例。返回的位置仅在本次访问期间有效。
    pub(super) fn modifier_position(
        &mut self,
        owner: UnitId,
        variable: &ModifierVariable,
    ) -> Result<(UnitId, usize), String> {
        let id = &variable.id;
        if variable.key.is_empty() {
            return Err(format!("empty modifier variable key on {id}"));
        }
        let kind = self.modifier_index.required(id)?;
        let source = self.expression_target(owner, variable.source)?;
        let holder = self.expression_target(owner, variable.holder)?;
        let mut matches = self.units[holder]
            .modifiers
            .instances
            .iter()
            .enumerate()
            .filter(|(_, m)| m.is_from(kind, source) && !m.shared());
        let (index, _) = matches
            .next()
            .ok_or_else(|| format!("missing modifier {id} from {source} on {holder}"))?;
        if matches.next().is_some() {
            return Err(format!("ambiguous modifier {id} from {source} on {holder}"));
        }
        Ok((holder, index))
    }

    /// 按表达式所属单位解析单个绑定目标，缺失或传入群体选择器时报错。
    pub(super) fn expression_target(
        &mut self,
        owner: UnitId,
        target: Target,
    ) -> Result<UnitId, String> {
        if let Self::Hit(_, hit) = self {
            return hit.unit(target);
        }
        self.unit_binding(owner, target, None)?.ok_or_else(|| {
            match target {
                Target::AbilityTargetMemosprite => "missing ability target's living memosprite",
                Target::OwnedMemosprite => "missing living memosprite",
                Target::MemospriteOwner => "missing living memosprite owner",
                Target::EnemySummoner => "missing living enemy summoner",
                Target::EventSource => "missing event source unit",
                Target::EventTarget => "missing event target",
                Target::ActionCaster => "missing action caster",
                Target::AbilityTarget => "missing ability target",
                Target::ContextTarget => "missing context target",
                _ => return format!("unsupported expression target {target:?}"),
            }
            .into()
        })
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn target_context_value(&self, field: TargetContextField) -> Result<f64, String> {
        use TargetContextField::*;
        let target = self.target_context.target.ok_or("missing context target")?;
        let frame = self.target_context.frame.ok_or("missing target context")?;
        let bounce = || frame.bounce.ok_or("missing bounce context");
        Ok(match field {
            TargetIndex => frame.target_index as f64,
            SelectionCount => frame
                .selection_count
                .ok_or("missing selection count")?
                .get() as f64,
            HitIndex => frame.hit_index.ok_or("missing hit index")? as f64,
            BounceIndex => f64::from(bounce()?.index),
            PreviousHits => f64::from(bounce()?.previous_hits),
            RepeatFactor => bounce()?.repeat_factor,
            IsPrimary => f64::from(target == frame.primary.ok_or("missing primary target")?),
            Distance => {
                let primary = frame.primary.ok_or("missing primary target for distance")?;
                use BattlePosition::Line;
                let unit = &self.units[target];
                match (frame.anchor, unit.position) {
                    (
                        Some(Line { row, slot }),
                        Some(Line {
                            row: other,
                            slot: dest,
                        }),
                    ) if row == other && self.units[primary].ally == unit.ally => {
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
        if stat == Attribute::Speed {
            if let Some(mirror) = self.pending_mirror(actor) {
                return Ok(match read {
                    Read::Basic => mirror.basic_speed,
                    Read::Total => self.panel_speed(actor),
                });
            }
        }
        let unit = &self.units[actor];
        let stats = unit.spec.stats;
        let inactive = &self.rules().inactive_turns;
        if stat == Attribute::Speed && stats.speed == 0. && inactive.contains(&unit.spec.rule_id) {
            return Ok(0.);
        }
        let base = match stat {
            Attribute::Speed => unit.unmodified_speed,
            Attribute::Attack => stats.attack,
            Attribute::Defense => stats.defense,
            Attribute::CritRate => stats.crit_rate,
            Attribute::CritDamage => stats.crit_damage,
            Attribute::DamageBonus => stats.damage_bonus,
            Attribute::HealingBonus => stats.healing_bonus,
            Attribute::EnergyRegenRate => 1.0,
            Attribute::BreakEffect => unit.borrowed.as_ref().map_or(0., |b| b.break_effect),
            Attribute::BreakEfficiency => unit.borrowed.as_ref().map_or(0., |b| b.break_efficiency),
            Attribute::Elation
            | Attribute::EffectHit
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
            if let Some(rule) = self.listeners.performers.personal(actor).critical {
                return rule.adjust(stat, value, unit, &|| {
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
        if self.units[actor].modifiers.reduction_disabled() {
            return Ok(1.0);
        }
        self.damage_retention(actor)
    }

    /// 结算时直接使用承伤倍率，避免很小的倍率经两次相减后丢失。
    pub(super) fn damage_retention(&self, actor: UnitId) -> Result<f64, String> {
        let unit = &self.units[actor];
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
        let modifiers = &self.units[actor].modifiers;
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
        self.rules()
            .base_attack
            .get(&self.owner_id(actor))
            .copied()
            .unwrap_or(self.units[actor].spec.stats.attack)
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
        if !self.units[actor].modifiers.touches(stat) {
            return Ok(base);
        }
        let path = Path {
            key: (actor, stat, read),
            parent,
        };
        self.apply_attribute_changes::<INHERITING>(&path, base)
    }

    fn apply_attribute_changes<const INHERITING: bool>(
        &self,
        path: &Path<'_>,
        base: f64,
    ) -> Result<f64, String> {
        let (actor, stat, read) = path.key;
        let unit = &self.units[actor];
        for (depth, step) in std::iter::successors(path.parent, |step| step.parent).enumerate() {
            if step.key == path.key {
                return Err(format!(
                    "cyclic attribute conversion on {} {stat:?}",
                    unit.spec.rule_id
                ));
            }
            if depth >= 32 {
                return Err("attribute conversion chain exceeds 32 links".into());
            }
        }
        let query = |stat, read| self.attribute::<INHERITING>(actor, stat, read, Some(path));
        // 继承计入忆灵基本区。主人按总值读取，共用转化路径以检测反向依赖。
        let mut delta = match unit.modifiers.inherited(stat) {
            Some(binding) => {
                binding.read(|source| self.inherited_amount(source, stat, Some(path)))?
            }
            None => 0.0,
        };
        let mut defense_ratio = 0.0;
        for instance in &unit.modifiers.instances {
            if !instance.touches(stat)
                || INHERITING && instance.positive(Property::ExcludeFromInheritance)
            {
                continue;
            }
            let stacks = f64::from(instance.state.stacks);
            for &(property, value) in &instance.values {
                if property.contribution_attribute() != Some(stat)
                    || matches!(property, Property::Snapshot {layer, ..} if !layer.included(read))
                {
                    continue;
                }
                delta += match property {
                    Property::AttackAddedRatio | Property::HitAttackAddedRatio => {
                        self.base_attack_stat(actor) * value * stacks
                    }
                    Property::VulnerabilityOnce => value,
                    Property::VulnerabilityPerGroup { size } => {
                        value * f64::from(instance.state.stacks / size)
                    }
                    Property::AttackBonusIfEffectHit { threshold_percent } => {
                        if query(Attribute::EffectHit, Read::Total)?
                            >= f64::from(threshold_percent) / 100.
                        {
                            self.base_attack_stat(actor) * value * stacks
                        } else {
                            continue;
                        }
                    }
                    Property::ZeroDefense if value > 0. => return Ok(0.),
                    Property::DefenseAddedRatio => {
                        defense_ratio += value * stacks;
                        continue;
                    }
                    Property::CritDamageWhileShieldedBySource => {
                        let source = instance.state.source;
                        if !self.units[source].alive() || !unit.shields.has_source(source) {
                            continue;
                        }
                        value * stacks
                    }
                    Property::OverflowCritDamage if read == Read::Basic => continue,
                    Property::OverflowCritDamage => {
                        let rate = query(Attribute::CritRate, Read::Basic)?;
                        // 层数提高暴击率，溢出部分只转化一次。
                        (rate - 1.).max(0.) * value
                    }
                    Property::SpeedAddedRatio => value * unit.modifiers.base_speed * stacks,
                    Property::TauntRatio => unit.spec.stats.taunt * value * stacks,
                    _ => value * stacks,
                };
            }
            // 普通贡献已全部进入数值表时，跳过对声明的第二轮遍历。
            if instance.values.as_slice().len() == instance.definition.properties.len() {
                continue;
            }
            for change in &instance.definition.properties {
                let PropertyBinding::Conversion {
                    target,
                    layer,
                    evaluator,
                    value,
                } = change.binding()
                else {
                    continue;
                };
                if stat == target && layer.included(read) {
                    let owner = evaluator.unit(instance.state.source, actor);
                    delta += value
                        .read(|expr| ValueContext::Query(self).formula(owner, expr, Some(path)))?
                        * stacks;
                }
            }
        }
        if stat == Attribute::Defense {
            return self.modified_defense(actor, base + delta, defense_ratio);
        }
        finite(base + delta, "modified attribute")
    }
}
