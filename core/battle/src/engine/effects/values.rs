//! 写入动态变量，读取表达式与运行时条件。
use crate::engine::*;
use crate::expression::Expression;
use crate::model::performers::ResourceId;

fn compare(l: f64, comparison: Comparison, r: f64) -> bool {
    match comparison {
        Comparison::Equal => l == r,
        Comparison::NotEqual => l != r,
        Comparison::Greater => l > r,
        Comparison::GreaterEqual => l >= r,
        Comparison::Less => l < r,
        Comparison::LessEqual => l <= r,
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 常量和当前事件参数在本次写入中共用。属性、生命与变量都属于各自的接收者。
    pub(super) fn set_dynamic_value(
        &mut self,
        actor: usize,
        action: &str,
        key: &str,
        value: &Expression,
        target: Target,
    ) -> Result<(), String> {
        // 退场回调仍可清理已死亡实例上的变量。
        if target == Target::EventTarget {
            if let Some(i) = self.event.target.filter(|&i| !self.units[i].alive()) {
                let amount = self.evaluate(i, value)?;
                self.write_dynamic_value(actor, i, key, amount)?;
                return Ok(());
            }
        }
        // 清理标记时仍能访问刚耗尽一条生命、尚未结算下一阶段的同一敌人。
        let mut targets = if target == Target::EnemyField {
            self.enemy_field(actor, true)
        } else {
            self.state_targets(actor, action, target)?
        };
        let recipients: &[usize] = targets.as_mut_slice();
        match value {
            Expression::Constant { .. } | Expression::Event { .. } => {
                if let Some(&first) = recipients.first() {
                    let amount = self.evaluate(first, value)?;
                    for &recipient in recipients {
                        self.write_dynamic_value(actor, recipient, key, amount)?;
                    }
                }
            }
            _ => {
                for &recipient in recipients {
                    let amount = self.evaluate(recipient, value)?;
                    self.write_dynamic_value(actor, recipient, key, amount)?;
                }
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn write_dynamic_value(
        &mut self,
        actor: usize,
        recipient: usize,
        key: &str,
        amount: f64,
    ) -> Result<(), String> {
        if self.timer_owns_value(recipient, key) {
            return Err(format!("use SetTimer to change active timer {key:?}"));
        }
        self.store_dynamic_value(actor, recipient, key, amount)
    }

    pub(super) fn store_dynamic_value(
        &mut self,
        _actor: usize,
        recipient: usize,
        key: &str,
        amount: f64,
    ) -> Result<(), String> {
        if let Some(id) = self.units[recipient].dynamic_values.resolve(key) {
            return self.write_resource(_actor, recipient, id, amount);
        }
        let amount = match self.units[recipient].ultimate_resource {
            Some(balance) if balance.dynamic_key() == Some(key) => {
                balance.clamp(&self.units[recipient], amount, || {
                    self.elation_promoted(recipient)
                })
            }
            _ => amount,
        };
        let values = &mut self.units[recipient].dynamic_values;
        if values.update(key, |_| amount).is_none() {
            values.insert(key.to_owned(), amount);
        }
        trace!(
            self,
            "dynamic_value",
            _actor,
            Some(recipient),
            Some(key),
            Some(amount),
            None,
        );
        Ok(())
    }

    /// 付款、角色事件和场景效果共用的写入顺序。仅诊断和奖励动作需要资源名称。
    pub(in crate::engine) fn write_resource(
        &mut self,
        _actor: usize,
        recipient: usize,
        id: ResourceId,
        amount: f64,
    ) -> Result<(), String> {
        let unit = &self.units[recipient];
        let rule = unit.value_rules.iter().find(|rule| rule.id == id).copied();
        let amount = match unit.ultimate_resource {
            Some(balance) if matches!(balance.storage, state::BalanceStorage::Bound(resource) if resource == id) => {
                balance.clamp(unit, amount, || self.elation_promoted(recipient))
            }
            _ => amount,
        };
        let values = &mut self.units[recipient].dynamic_values;
        let old = values.replace(id, amount);
        trace!(
            self,
            "dynamic_value",
            _actor,
            Some(recipient),
            Some(self.units[recipient].dynamic_values.name(id)),
            Some(amount),
            None
        );
        let Some(rule) = rule.filter(|_| old != amount) else {
            return Ok(());
        };
        // 奖励可再次写入变量或造成伤害，先让嵌套效果看到本次写入和新面板。
        if rule.damage_bonus {
            self.units[recipient].modifiers.currency_wars_revision += 1;
        }
        if rule
            .extend_buffs
            .is_some_and(|trigger| trigger(old, amount))
        {
            self.extend_buffs(recipient);
        }
        if let Some(on_gain) = rule.on_gain {
            let unit = &self.units[recipient];
            if amount > old && unit.alive() {
                let values = self.performer_values(recipient);
                let effects = on_gain(&values, old, amount);
                self.apply_effects(recipient, unit.dynamic_values.name(id), &effects)?;
            }
        }
        Ok(())
    }

    pub(super) fn extend_buffs(&mut self, i: usize) {
        for m in &mut self.units[i].modifiers.instances {
            if m.dot.is_some()
                || m.break_tick.is_some()
                || self.modifier_index[m.state.id]
                    .status
                    .is_some_and(|s| s.kind != StatusKind::Buff)
            {
                continue;
            }
            if let Some(left) = &mut m.state.remaining_ticks {
                *left = left.saturating_add(1);
            }
        }
    }

    fn team_damage_to_enemy(&self, actor: usize) -> bool {
        let (Some(source), Some(target), EventResult::Damage(_) | EventResult::Received(_, _)) =
            (self.event.source, self.event.target, self.event.change)
        else {
            return false;
        };
        let owner = match source {
            Source::Unit(i) => i,
            Source::Axis(i) => match self.axes[i].kind {
                AxisKind::Normal(unit) | AxisKind::Summon { owner: unit, .. } => unit.0,
                AxisKind::Timer { .. } | AxisKind::Independent(_) | AxisKind::Countdown => {
                    return false
                }
            },
        };
        let team = self.units[actor].ally;
        !self.is_opening_event(owner)
            && self.units[owner].ally == team
            && self.units[target].ally != team
    }

    fn any_status_target(
        &self,
        actor: usize,
        target: &Target,
        matches: impl Fn(&state::CombatUnit<'_>) -> bool,
    ) -> Result<bool, String> {
        // 濒死回调内本人仍持有状态，和 state_targets 对零血实例的写入范围一致。
        if *target == Target::SelfUnit
            && self.units[actor].pending_zero
            && self.event.target == Some(actor)
        {
            return Ok(matches(&self.units[actor]));
        }
        let context = if *target == Target::ContextTarget {
            Some(
                self.context_target
                    .ok_or("context target modifier check used outside a target scope")?,
            )
        } else {
            None
        };
        Ok(self.field.members().iter().any(|&i| {
            let u = &self.units[i];
            let selected = match target {
                Target::SelfUnit => i == actor,
                Target::OwnedMemosprite => Some(i) == self.owned_memosprite(actor),
                Target::AbilityTargetMemosprite => {
                    Some(i) == self.bound_target.and_then(|t| self.owned_memosprite(t))
                }
                Target::MemospriteOwner => Some(i) == self.memosprite_owner(actor),
                Target::ActionCaster => Some(i) == self.action_caster(),
                Target::EventSource => Some(i) == self.event.source.and_then(Source::unit),
                Target::EventTarget => Some(i) == self.event.target,
                Target::AbilityTarget => Some(i) == self.bound_target,
                Target::ContextTarget => Some(i) == context,
                // 持有状态的存活队友即使暂时不可选，状态也仍然有效。
                Target::AllAllies => u.ally == self.units[actor].ally,
                Target::AllEnemies => self.is_primary_enemy(actor, i),
                Target::EnemyAuraRecipients => u.ally != self.units[actor].ally,
                _ => false,
            };
            selected && u.alive() && matches(u)
        }))
    }

    /// 读取当前动作和命中上下文，短路计算条件树。
    pub(in crate::engine) fn condition(
        &self,
        actor: usize,
        condition: &Condition,
    ) -> Result<bool, String> {
        Ok(match condition {
            Condition::SkillTargetsSelf => self.skill_targets_ally(actor)?,
            Condition::AbilityTargetIsMemosprite => self
                .bound_target
                .is_some_and(|i| self.units[i].alive() && self.memosprite_owner(i).is_some()),
            Condition::HasSummon { target } => {
                let owner = self.expression_target(actor, *target)?;
                self.units[owner].alive()
                    && (self.memosprite_owner(owner).is_some()
                        || self.owned_memosprite(owner).is_some()
                        || self.summons.iter().any(|s| {
                            let axis = &self.axes[s.axis];
                            axis.unit() == owner && axis.active(&self.units)
                        }))
            }
            Condition::NoReadyEnemy => !self.active_axes().any(|(axis, a)| {
                a.remaining == 0.
                    && a.is_enemy(&self.units)
                    && self.turn.map(state::NaturalTurn::axis) != Some(axis)
            }),
            Condition::EnemyTimelineSuspended => self.enemy_timeline_suspension.active(),
            Condition::CycleCountdownSuspended => self.cycle_suspension.active(),
            Condition::TeamDamageToEnemy => self.team_damage_to_enemy(actor),
            Condition::TeamAttackHitEnemy => {
                self.finished_attack_recipients(actor)
                    .is_some_and(|targets| {
                        targets
                            .iter()
                            .any(|&i| self.units[i].ally != self.units[actor].ally)
                    })
            }
            Condition::AttackIncludesFollowUp => {
                self.finished_hit_list().is_some() && self.attack.any_insert_hit
            }
            Condition::AllyAttackHitEnemy => self.ally_attack_hit_enemy(actor),
            Condition::EnemyAttackHitFront => {
                matches!(self.reaction, Some(Reaction::FrontAttacked))
                    && self.units[actor].ally
                    && self.finished_hit_list().is_some()
            }
            Condition::EnemyAttackHitFrontCharacter => {
                self.event
                    .source
                    .and_then(Source::unit)
                    .is_some_and(|i| !self.units[i].ally)
                    && self.units[actor].ally
                    && self.finished_hit_list().is_some_and(|targets| {
                        targets.iter().any(|&i| {
                            self.is_participating_character(i)
                                && self.units[i].on_row(BattleRow::Front)
                        })
                    })
            }
            Condition::AttackHitSelf => self
                .finished_hit_list()
                .is_some_and(|targets| targets.contains(&actor)),
            Condition::DotElement { element } => {
                self.event.damage().and_then(|d| d.dot_element) == Some(*element)
            }
            Condition::EventTargetHasDot { element } => self
                .event
                .target
                .is_some_and(|i| self.units[i].modifiers.has_dot(*element)),
            Condition::EventSourceOnRow { row, roster_only } => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    (!*roster_only || self.is_participating_character(i))
                        && self.units[i].on_row(*row)
                })
            }
            Condition::ContextTargetIsCharacter => self
                .context_target
                .is_some_and(|i| self.is_participating_character(i)),
            Condition::EventTargetIsCharacter => self
                .event
                .target
                .is_some_and(|i| self.is_participating_character(i)),
            Condition::EventTargetElite => self.event.target.is_some_and(|i| {
                let unit = &self.units[i];
                !unit.ally && self.elite_or_boss(unit.spec.id)
            }),
            Condition::EventTargetBoss => self.event.target.is_some_and(|i| {
                let unit = &self.units[i];
                !unit.ally && self.is_boss(unit.spec.id)
            }),
            Condition::InAction => self.current_action.is_some(),
            Condition::IsNormalEnemy { target } => {
                self.any_status_target(actor, target, |unit| {
                    !unit.ally && !self.elite_or_boss(unit.spec.id)
                })?
            }
            Condition::HasDispellableDebuff { target } => {
                self.any_status_target(actor, target, |unit| {
                    unit.modifiers.instances.iter().any(|m| {
                        super::control::dispellable(m, StatusKind::Debuff, &self.modifier_index)
                    })
                })?
            }
            Condition::EventTargetInTeam => self
                .event
                .target
                .is_some_and(|i| self.units[i].ally == self.units[actor].ally),
            Condition::EventTargetOnRow { row } => self
                .event
                .target
                .is_some_and(|i| self.units[i].on_row(*row)),
            Condition::ContextTargetIsEventSource => {
                let target = self.context_target.ok_or("missing scoped target")?;
                self.event.source.and_then(Source::unit) == Some(target)
            }
            Condition::FrontHpAtMost { fraction } | Condition::LivingFrontHpAtMost { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("front HP threshold must be in [0, 1]".into());
                }
                let all_living = matches!(condition, Condition::LivingFrontHpAtMost { .. });
                self.field.side(self.units[actor].ally).iter().any(|&i| {
                    let unit = &self.units[i];
                    unit.on_row(BattleRow::Front)
                        && (if all_living {
                            unit.alive()
                        } else {
                            self.selectable(actor, i)
                        })
                        && unit.hp <= unit.health.max_hp * fraction
                })
            }
            Condition::RosterHp {
                row,
                comparison,
                fraction,
                include_unselectable,
            } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("roster HP threshold must be in [0, 1]".into());
                }
                self.field.side(self.units[actor].ally).iter().any(|&i| {
                    let unit = &self.units[i];
                    self.roster_on_row(i, *row)
                        && (*include_unselectable || self.selectable(actor, i))
                        && compare(unit.hp, *comparison, unit.health.max_hp * fraction)
                })
            }
            Condition::CanRescue => self.can_rescue(actor),
            Condition::CanFollowUp => {
                self.can_act(actor) && !self.units[actor].modifiers.restricted(Permission::FollowUp)
            }
            Condition::EventSourceIsEnemy => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    !self.is_opening_event(i) && self.units[i].ally != self.units[actor].ally
                })
            }
            Condition::CurrentActorInTeam => self
                .extra_turns
                .last()
                .map(|turn| turn.owner)
                .or_else(|| self.turn.map(|turn| self.axes[turn.axis()].unit()))
                .is_some_and(|i| self.units[i].ally == self.units[actor].ally),
            Condition::TurnRosterSpentAtLeast { amount } => self
                .extra_turns
                .last()
                .map(|turn| turn.roster_spent)
                .or_else(|| self.turn.map(|_| self.natural_roster_spent))
                .is_some_and(|spent| spent >= *amount),
            Condition::EventSourceInTeam => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    !self.is_opening_event(i) && self.units[i].ally == self.units[actor].ally
                })
            }
            Condition::EventSourceIsTeammate => self
                .event
                .source
                .and_then(Source::unit)
                .is_some_and(|i| i != actor && self.units[i].ally == self.units[actor].ally),
            Condition::AfterFirstWave => self.wave > 0,
            Condition::HasSelectableEnemy => self.has_selectable_enemy(actor),
            Condition::HasLivingEnemy => self.has_living_enemy(actor),
            Condition::ElationPromoted => self.elation_promoted(actor),
            Condition::HasAhaMoment => self.input.mechanics.aha_moment.is_some(),
            Condition::ExtraTurn => self.in_extra_turn(actor),
            Condition::HasBanger => self.banger(actor) > 0.,
            Condition::AbilityTargetIsSelf => self.bound_target == Some(actor),
            Condition::CanFundFollowUp {
                action,
                available,
                cost,
            } => {
                let spec = &self.units[actor].spec;
                let id =
                    Self::follow_up_index(&spec.actions, spec.id, action, "reserved follow-up")?;
                if *cost == 0 {
                    return Err(format!("invalid follow-up reservation {action:?}"));
                }
                let queued = self.pending.follow_ups(actor, id).count();
                self.evaluate(actor, available)? >= (queued + 1) as f64 * f64::from(*cost)
            }
            Condition::HasPendingReplay => self
                .action_caster()
                .is_some_and(|i| self.pending.has_pending_replay(i)),
            Condition::HasElationSkill { target } => {
                self.any_status_target(actor, target, |u| self.elation_skill(u.spec.id).is_some())?
            }
            Condition::IsFreeUltimate => self
                .current_action
                .is_some_and(|a| a.mode == CastMode::FreeUltimate),
            Condition::AbilityTargetHasWeakness { element } => {
                self.target_has_weakness(self.bound_target, *element, "ability")?
            }
            Condition::ContextTargetHasWeakness { element } => {
                let target = self
                    .context_target
                    .ok_or("context target weakness used outside a target scope")?;
                self.target_has_weakness(Some(target), *element, "context")?
            }
            Condition::ToughnessBroken { target } => {
                let index = match target {
                    Target::SelfUnit => Some(actor),
                    Target::OwnedMemosprite => self.owned_memosprite(actor),
                    Target::AbilityTargetMemosprite => {
                        self.bound_target.and_then(|t| self.owned_memosprite(t))
                    }
                    Target::MemospriteOwner => self.memosprite_owner(actor),
                    Target::ActionCaster => self.action_caster(),
                    Target::AbilityTarget => self.bound_target,
                    Target::ContextTarget => Some(
                        self.context_target
                            .ok_or("context target toughness check used outside a target scope")?,
                    ),
                    Target::EventSource => self.event.source.and_then(Source::unit),
                    Target::EventTarget => self.event.target,
                    _ => return Err(format!("unsupported toughness_broken target {target:?}")),
                };
                index.is_some_and(|i| self.units[i].alive() && self.units[i].toughness_broken)
            }
            Condition::TeammateAttackHitModifier { id } => {
                self.finished_hit_list().is_some()
                    && self.attack.owner.is_some_and(|owner| {
                        owner != actor && self.units[owner].ally == self.units[actor].ally
                    })
                    && self
                        .modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.attack.hit_modifiers.contains(&key))
            }
            Condition::FrontAttackHitModifier { id } => {
                self.current_summon.is_none()
                    && self
                        .attack
                        .owner
                        .is_some_and(|owner| self.units[owner].on_row(BattleRow::Front))
                    && self.finished_attack_recipients(actor).is_some()
                    && self
                        .modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.attack.hit_modifiers.contains(&key))
            }
            Condition::PhasingEnemyHasModifier { id } => {
                self.modifier_index.resolve(id).is_some_and(|key| {
                    self.pending_phases.iter().any(|&i| {
                        let unit = &self.units[i];
                        unit.ally != self.units[actor].ally && unit.modifiers.contains(key)
                    })
                })
            }
            Condition::HasModifier { id, target } => {
                let key = self.modifier_index.resolve(id);
                self.any_status_target(actor, target, |unit| {
                    key.is_some_and(|id| unit.modifiers.contains(id))
                })?
            }
            Condition::HasDot { element, target } => {
                element.validate_dot()?;
                self.any_status_target(actor, target, |unit| unit.modifiers.has_dot(*element))?
            }
            Condition::Compare {
                left,
                comparison,
                right,
            } => {
                let l = self.evaluate(actor, left)?;
                let r = self.evaluate(actor, right)?;
                compare(l, *comparison, r)
            }
            Condition::ActionKind { kind } => self.current_action.is_some_and(|a| a.kind == *kind),
            Condition::SingleAllyTarget => self.action_targets_single_ally(actor),
            Condition::ExtraSkill => self
                .current_action
                .is_some_and(|a| a.mode == CastMode::ExtraSkill),
            Condition::HasShield { target, key } => {
                self.any_status_target(actor, target, |unit| unit.shields.has(actor, *key))?
            }
            Condition::AttackedWithShield { key } => {
                matches!(self.event.change, EventResult::Received(_, _))
                    && self
                        .event
                        .target
                        .is_some_and(|i| self.attack.hit_shields.contains(&(i, actor, *key)))
            }
            Condition::ShieldKey { key } => {
                matches!(self.event.change, EventResult::Shield {key: Some(k),..} if k==*key)
            }
            Condition::EventHpBelow { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("event HP threshold must be in [0, 1]".into());
                }
                let i = self
                    .event
                    .target
                    .ok_or("HP threshold requires event target")?;
                let unit = &self.units[i];
                unit.hp < unit.health.max_hp * fraction
            }
            Condition::EventFlag { flag } => self.event.matches(actor, *flag),
            Condition::HitAttackType { attack_type } => {
                self.event.damage().and_then(|d| d.attack_type).is_some_and(
                    |(original, regarded_as)| {
                        original == *attack_type || regarded_as == Some(*attack_type)
                    },
                )
            }
            Condition::Not { condition } => !self.condition(actor, condition)?,
            Condition::All { conditions } => {
                let mut yes = true;
                for c in conditions {
                    if !self.condition(actor, c)? {
                        yes = false;
                        break;
                    }
                }
                yes
            }
            Condition::Any { conditions } => {
                let mut yes = false;
                for c in conditions {
                    if self.condition(actor, c)? {
                        yes = true;
                        break;
                    }
                }
                yes
            }
        })
    }

    /// 属性削韧和显式弱点条件要求提供自然弱点，覆盖全部弱点时可直接判定。
    pub(super) fn target_has_weakness(
        &self,
        target: Option<usize>,
        element: Element,
        scope: &str,
    ) -> Result<bool, String> {
        let Some(target) = target.filter(|&index| self.units[index].alive()) else {
            return Ok(false);
        };
        if self.weakness_override(target).is_some() {
            return Ok(true);
        }
        let id = self.units[target].spec.id;
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(id)
            .ok_or_else(|| format!("missing natural weaknesses for {scope} target {id:?}"))?;
        Ok(self.matches_weakness(target, element, natural))
    }

    /// 检查当前动作是否为已绑定单个我方主目标、且不含全体或扩散友方效果的技能。
    fn action_targets_single_ally(&self, actor: usize) -> bool {
        let Some(active) = self.current_action else {
            return false;
        };
        let Some(caster) = self.action_caster() else {
            return false;
        };
        let Some(target) = self.bound_target else {
            return false;
        };
        self.targets_allies(caster, active.definition)
            && self.units[target].ally == self.units[actor].ally
            && !has_multi_ally_target(&active.definition.effects, 0)
    }
}

fn is_multi_ally(target: Target) -> bool {
    matches!(target, Target::AllAllies | Target::ParticipantRoster)
}

/// 递归检测动作效果是否包含全体友方、整排友方或友方扩散目标。
/// 仅匹配战斗引擎层已存在的通用 `Target` 与 `TargetArea` 变体，
/// 确保独立光环或跨排辅助机制不会被误判为多目标主技能。
fn has_multi_ally_target(effects: &[Effect], depth: usize) -> bool {
    if depth >= 64 {
        return true;
    }
    effects.iter().any(|effect| match effect {
        Effect::GiveBanger { target, .. }
        | Effect::RequestElation { target, .. }
        | Effect::Heal { target, .. }
        | Effect::DynamicHeal { target, .. }
        | Effect::Shield { target, .. }
        | Effect::LayeredShield { target, .. }
        | Effect::AddModifier { target, .. }
        | Effect::TransferModifier { target, .. }
        | Effect::Dispel { target, .. }
        | Effect::DispelLatest { target, .. }
        | Effect::Energy { target, .. }
        | Effect::DynamicEnergy { target, .. }
        | Effect::RegenerateEnergy { target, .. }
        | Effect::UltimateResource { target, .. }
        | Effect::ActivateUltimate { target }
        | Effect::Speed { target, .. }
        | Effect::Advance { target, .. }
        | Effect::AdvanceAxes { target, .. }
        | Effect::AdvanceNext { target, .. }
        | Effect::AdvanceWithSummons { target, .. }
        | Effect::MakeTargetReady { target }
        | Effect::SetHpFraction { target, .. }
        | Effect::ConsumeHp { target, .. }
        | Effect::ResetHpLoss { target }
        | Effect::SetMemospriteHp { target, .. }
        | Effect::SupplyMemospriteHp { target, .. }
        | Effect::SetDynamicValue { target, .. }
        | Effect::Request { target, .. } => is_multi_ally(*target),
        Effect::RequestOrdered { target, .. } => target.is_some_and(is_multi_ally),
        Effect::Chance {
            target, effects, ..
        } => is_multi_ally(*target) || has_multi_ally_target(effects, depth + 1),
        Effect::WithTargets { selection, effects } => {
            let multi_friendly = selection.side == TargetSide::Friendly
                && match selection.area {
                    TargetArea::All
                    | TargetArea::AllIncludingUnselectable
                    | TargetArea::Row(_)
                    | TargetArea::RowIncludingUnselectable(_)
                    | TargetArea::RosterRow(_)
                    | TargetArea::RosterRowIncludingUnselectable(_)
                    | TargetArea::AllyBlast(_)
                    | TargetArea::ContextAllyBlast
                    | TargetArea::Support
                    | TargetArea::Beyond
                    | TargetArea::Neighbors
                    | TargetArea::AbilitySplash => true,
                    TargetArea::Slot { .. }
                    | TargetArea::Ally(_)
                    | TargetArea::AllyIncludingUnselectable(_)
                    | TargetArea::AttackTargets
                    | TargetArea::Blast
                    | TargetArea::Splash
                    | TargetArea::ContextBlast
                    | TargetArea::ContextSplash => false,
                };
            multi_friendly || has_multi_ally_target(effects, depth + 1)
        }
        Effect::Conditional {
            then_effects,
            else_effects,
            ..
        } => {
            has_multi_ally_target(then_effects, depth + 1)
                || has_multi_ally_target(else_effects, depth + 1)
        }
        Effect::PreselectedVolley {
            opening, effects, ..
        } => has_multi_ally_target(opening, depth + 1) || has_multi_ally_target(effects, depth + 1),
        Effect::DynamicChance { effects, .. }
        | Effect::Limited { effects, .. }
        | Effect::Repeat { effects, .. }
        | Effect::WithDynamicScope { effects, .. }
        | Effect::WithAttackTypeAlias { effects, .. }
        | Effect::ForEachAttackTarget { effects }
        | Effect::WithEnemyTargets { effects, .. }
        | Effect::WithScoredEnemy { effects, .. }
        | Effect::AttackSegment { effects }
        | Effect::AttackInstance { effects }
        | Effect::LinkedAttackInstance { effects, .. }
        | Effect::DynamicBounce { effects, .. }
        | Effect::RequestCounterOnAllyAttacked {
            on_queued: effects, ..
        }
        | Effect::RequestFrontCounterOnAllyAttacked {
            on_queued: effects, ..
        } => has_multi_ally_target(effects, depth + 1),
        Effect::RetargetAttackRandom {
            effects,
            empty_effects,
        } => {
            has_multi_ally_target(effects, depth + 1)
                || has_multi_ally_target(empty_effects, depth + 1)
        }
        _ => false,
    })
}
