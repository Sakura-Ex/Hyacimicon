//! 写入动态变量，读取表达式与运行时条件。
use crate::engine::operations::{Targets, ValueContext};
use crate::engine::*;
use crate::expression::Expression;
use crate::variables::VariableId;

impl<F: DamageFormula> State<'_, F> {
    /// 常量和当前事件参数在本次写入中共用。属性、生命与变量都属于各自的接收者。
    pub(super) fn set_dynamic_value(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        key: &crate::variables::ValueKey,
        value: &Expression,
        target: Target,
    ) -> Result<(), String> {
        let event_target = self.event.target;
        let targets = match target {
            // 退场回调仍可清理已死亡实例上的变量。
            Target::EventTarget if event_target.is_some_and(|i| !self.units[i].alive()) => {
                Targets::One(event_target)
            }
            // 清理标记时仍能访问刚耗尽一条生命、尚未结算下一阶段的同一敌人。
            Target::EnemyField => self.enemy_field(actor, true),
            _ => self.variable_targets(actor, action, target)?,
        };
        let mut shared = None;
        for recipient in targets {
            let amount = match shared {
                Some(amount) => amount,
                None => {
                    let amount = self
                        .effect_values(actor, action)
                        .evaluate(recipient, value)?;
                    if matches!(
                        value,
                        Expression::Constant { .. } | Expression::Event { .. }
                    ) {
                        shared = Some(amount);
                    }
                    amount
                }
            };
            self.write_dynamic_value(actor, recipient, key, amount)?;
        }
        Ok(())
    }

    /// 沿用写入自身的选人规则。求值和限幅成功后才更新槽位，回放记录实际写入量。
    pub(super) fn set_local_variable(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: VariableId,
        value: &Expression,
    ) -> Result<(), String> {
        for owner in self.variable_targets(actor, action, Target::SelfUnit)? {
            let amount = self.effect_values(actor, action).evaluate(owner, value)?;
            let slot = self.units[owner].dynamic_values.local_slot(id)?;
            self.write_slot(actor, owner, slot, amount)?;
        }
        Ok(())
    }

    /// 解析变量的写入对象。保命者在同段暂时归零时仍可扣除自己的救援次数。
    fn variable_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        if target == Target::SelfUnit && self.pending_responder(actor) {
            return Ok(Targets::One(Some(actor)));
        }
        self.state_targets(actor, action, target)
    }

    fn source_character_or_sprite(&self) -> Option<UnitId> {
        self.source_actor(self.event.source?)
    }

    /// 查询和逐击加成只使用已绑定的主目标。
    pub(in crate::engine) fn condition(
        &self,
        actor: UnitId,
        condition: &Condition,
    ) -> Result<bool, String> {
        ValueContext::Query(self).condition(actor, condition)
    }
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    /// 在当前条件实际读取目标时解析存活单位。
    pub(super) fn condition_unit(
        &mut self,
        actor: UnitId,
        target: &Target,
        check: &str,
    ) -> Result<Option<UnitId>, String> {
        let index = match target {
            Target::SelfUnit => Some(actor),
            Target::OwnedMemosprite => self.owned_memosprite(actor),
            Target::AbilityTargetMemosprite => self
                .ability_target()?
                .and_then(|t| self.owned_memosprite(t)),
            Target::MemospriteOwner => self.memosprite_owner(actor),
            Target::ActionCaster => self.action_caster(),
            Target::AbilityTarget => self.ability_target()?,
            Target::ContextTarget => Some(
                self.target_context
                    .target
                    .ok_or("context target check used outside a target scope")?,
            ),
            Target::EventSource => self.event.source.and_then(Source::unit),
            Target::EventTarget => self.event.target,
            _ => return Err(format!("unsupported {check} target {target:?}")),
        };
        Ok(index.filter(|i| self.units[*i].alive()))
    }

    fn any_status_target(
        &mut self,
        actor: UnitId,
        target: &Target,
        matches: impl Fn(&Self, &state::CombatUnit<'_>) -> bool,
    ) -> Result<bool, String> {
        if let Self::Hit(_, hit) = *self {
            return Ok(matches(self, &self.units[hit.unit(*target)?]));
        }
        // 同段分摊的施救者可以在本人获救前查询待消费的状态。
        if *target == Target::SelfUnit
            && (self.pending_responder(actor)
                || self.away_during_form(actor)
                || self.units[actor].pending_zero && self.event.target == Some(actor))
        {
            return Ok(matches(self, &self.units[actor]));
        }
        let single = match target {
            Target::ContextTarget if self.target_context.target.is_none() => {
                return Err("context target modifier check used outside a target scope".into());
            }
            Target::SelfUnit
            | Target::OwnedMemosprite
            | Target::MemospriteOwner
            | Target::ActionCaster
            | Target::EventSource
            | Target::EventTarget
            | Target::ContextTarget
            | Target::AbilityTarget
            | Target::AbilityTargetMemosprite => self.condition_unit(actor, target, "modifier")?,
            _ => None,
        };
        Ok(self.field.members().iter().any(|&i| {
            let u = &self.units[i];
            let selected = match target {
                // 持有状态的存活队友即使暂时不可选，状态也仍然有效。
                Target::AllAllies => u.ally == self.units[actor].ally,
                Target::AllEnemies => self.is_primary_enemy(actor, i),
                Target::EnemyAuraRecipients => u.ally != self.units[actor].ally,
                _ => Some(i) == single,
            };
            selected && u.alive() && matches(self, u)
        }))
    }

    /// 读取当前动作和命中上下文，短路计算条件树。
    pub(in crate::engine) fn condition(
        &mut self,
        actor: UnitId,
        condition: &Condition,
    ) -> Result<bool, String> {
        use Condition::*;
        let event_target = self.event.target;
        let source_unit = self.event.source.and_then(Source::unit);
        let same_team = |i: UnitId| self.units[i].ally == self.units[actor].ally;
        let teammates = || self.field.side(self.units[actor].ally).iter().copied();
        Ok(match condition {
            Slowed { target } => {
                self.any_status_target(actor, target, |_, unit| unit.modifiers.slowed())?
            }
            HasModifierGroup { group, target } => {
                self.any_status_target(actor, target, |_, unit| {
                    unit.modifiers.group(*group).is_some()
                })?
            }
            HasDot { element, target } => {
                self.any_status_target(actor, target, |_, unit| unit.modifiers.has_dot(*element))?
            }
            Compare {
                left,
                comparison,
                right,
            } => comparison.test(self.evaluate(actor, left)?, self.evaluate(actor, right)?),
            Not { condition } => !self.condition(actor, condition)?,
            All { conditions } | Any { conditions } => {
                let stop = matches!(condition, Any { .. });
                for item in conditions {
                    if self.condition(actor, item)? == stop {
                        return Ok(stop);
                    }
                }
                !stop
            }
            ContextTargetHasWeakness { element } => {
                let target = match self {
                    Self::Hit(_, hit) => hit.victim,
                    _ => self
                        .target_context
                        .target
                        .ok_or("context target weakness used outside a target scope")?,
                };
                self.target_has_weakness(Some(target), *element, "context")?
            }
            // 其余条件依赖普通效果上下文，禁止命中规则隐式读取。
            _ if matches!(self, Self::Hit(..)) => {
                return Err("unsupported condition in hit bonus".into())
            }
            OwnedSprite { target } => self
                .condition_unit(actor, target, "owned sprite")?
                .is_some_and(|i| self.memosprite_owner(i) == Some(actor)),
            IsSprite { target } => self
                .condition_unit(actor, target, "sprite")?
                .is_some_and(|i| self.memosprite_owner(i).is_some()),
            SameUnit { left, right } => {
                let a = self.condition_unit(actor, left, "left unit")?;
                a.is_some() && a == self.condition_unit(actor, right, "right unit")?
            }
            IsCharacter { target } => self
                .condition_unit(actor, target, "character")?
                .is_some_and(|i| self.is_participating_character(i)),
            CharacterIs { target, character } => self
                .condition_unit(actor, target, "character id")?
                .and_then(|i| self.profile(i))
                .is_some_and(|p| p.character == *character),
            SharesPath { target } => self
                .condition_unit(actor, target, "path")?
                .is_some_and(|i| {
                    self.is_participating_character(i)
                        && self
                            .profile(i)
                            .and_then(|p| p.path)
                            .is_some_and(|p| self.path_count(i, p) >= 2)
                }),
            IsOpener { target } => self
                .condition_unit(actor, target, "opener")?
                .and_then(|i| self.profile(i))
                .is_some_and(|p| p.opener),
            CombatElement { target, element } => {
                let unit = self.expression_target(actor, *target)?;
                self.profile_element(unit)? == *element
            }
            MatchesSourceWeakness { target } => {
                let unit = self.condition_unit(actor, target, "weakness")?;
                self.target_has_weakness(unit, self.profile_element(actor)?, "source")?
            }
            Audience { audience } => self.current_audience() == Some(*audience),
            EnhancedBasic => self.current_enhanced_basic(),
            SkillTargetsSelf => self.skill_targets_ally(actor)?,
            AbilityTargetIsMemosprite => self
                .condition_unit(actor, &Target::AbilityTarget, "sprite")?
                .is_some_and(|i| self.memosprite_owner(i).is_some()),
            HasSummon { target } => {
                let owner = self.expression_target(actor, *target)?;
                self.units[owner].alive()
                    && (self.memosprite_owner(owner).is_some()
                        || self.owned_memosprite(owner).is_some()
                        || self.summons.iter().any(|s| {
                            let axis = &self.axes[s.axis];
                            axis.unit() == owner && axis.active(&self.units)
                        }))
            }
            NoReadyEnemy => !self.active_axes().any(|(axis, a)| {
                a.remaining == 0.
                    && a.is_enemy(&self.units)
                    && self.turn.map(state::NaturalTurn::axis) != Some(axis)
            }),
            EnemyTimelineSuspended => self.enemy_timeline_suspension.active(),
            CycleCountdownSuspended => self.cycle_suspension.active(),
            TeamDamageToEnemy => match (
                self.source_character_or_sprite(),
                event_target,
                self.event.change,
            ) {
                (
                    Some(owner),
                    Some(target),
                    EventResult::Damage(_) | EventResult::Received(_, _),
                ) => !self.is_opening_event(owner) && same_team(owner) && !same_team(target),
                _ => false,
            },
            TeamAttackHitEnemy => self.finished_attack_hit_enemy(actor),
            AttackHitBrokenEnemy | AttackHitDefenseDownEnemy => {
                let broken = matches!(condition, AttackHitBrokenEnemy);
                self.finished_attack_recipients(actor)
                    .is_some_and(|targets| {
                        targets.iter().any(|&id| {
                            let target = &self.units[id];
                            !same_team(id)
                                && if broken {
                                    target.toughness_broken
                                } else {
                                    target.modifiers.defense_down()
                                }
                        })
                    })
            }
            AttackIncludesFollowUp => {
                self.finished_hit_list().is_some() && self.attack.any_insert_hit
            }
            AllyAttackHitEnemy => self.ally_attack_hit_enemy(actor),
            EnemyAttackHitFront => {
                matches!(self.reaction, Some(Reaction::FrontAttacked))
                    && self.units[actor].ally
                    && self.finished_hit_list().is_some()
            }
            EnemyAttackHitFrontCharacter => {
                source_unit.is_some_and(|i| !self.units[i].ally)
                    && self.units[actor].ally
                    && self.finished_hit_list().is_some_and(|targets| {
                        targets.iter().any(|&i| {
                            self.is_participating_character(i)
                                && self.units[i].on_row(BattleRow::Front)
                        })
                    })
            }
            AttackHitSelf => self
                .finished_hit_list()
                .is_some_and(|targets| targets.contains(&actor)),
            AttackFromOtherUnit => {
                self.finished_hit_list().is_some()
                    && self
                        .attack
                        .owner
                        .is_some_and(|owner| owner != actor && !self.is_opening_event(owner))
            }
            DotElement { element } => {
                self.event.damage().and_then(|d| d.dot_element) == Some(*element)
            }
            EventTargetHasDot { element } => {
                event_target.is_some_and(|i| self.units[i].modifiers.has_dot(*element))
            }
            EventSourceOnRow { row, roster_only } => source_unit.is_some_and(|i| {
                (!*roster_only || self.is_participating_character(i)) && self.units[i].on_row(*row)
            }),
            ContextTargetIsCharacter => self
                .target_context
                .target
                .is_some_and(|i| self.is_participating_character(i)),
            EventTargetIsCharacter => {
                event_target.is_some_and(|i| self.is_participating_character(i))
            }
            EventTargetElite => event_target.is_some_and(|i| {
                let unit = &self.units[i];
                !unit.ally && self.elite_or_boss(unit.spec.rule_id)
            }),
            EventTargetBoss => event_target.is_some_and(|i| {
                let unit = &self.units[i];
                !unit.ally && self.is_boss(unit.spec.rule_id)
            }),
            InAction => self.current_action.is_some(),
            IsNormalEnemy { target } => self.any_status_target(actor, target, |state, unit| {
                !unit.ally && !state.elite_or_boss(unit.spec.rule_id)
            })?,
            HasDispellableDebuff { target } => {
                self.any_status_target(actor, target, |state, unit| {
                    unit.modifiers.instances.iter().any(|m| {
                        super::control::dispellable(m, StatusKind::Debuff, &state.modifier_index)
                    })
                })?
            }
            EventTargetInTeam => event_target.is_some_and(same_team),
            EventTargetOnRow { row } => event_target.is_some_and(|i| self.units[i].on_row(*row)),
            ContextTargetIsEventSource => {
                let target = self.target_context.target.ok_or("missing scoped target")?;
                source_unit == Some(target)
            }
            FrontHpAtMost { fraction } | LivingFrontHpAtMost { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("front HP threshold must be in [0, 1]".into());
                }
                let all_living = matches!(condition, LivingFrontHpAtMost { .. });
                teammates().any(|i| {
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
            RosterHp {
                row,
                comparison,
                fraction,
                include_unselectable,
            } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("roster HP threshold must be in [0, 1]".into());
                }
                teammates().any(|i| {
                    let unit = &self.units[i];
                    self.roster_on_row(i, *row)
                        && (*include_unselectable || self.selectable(actor, i))
                        && comparison.test(unit.hp, unit.health.max_hp * fraction)
                })
            }
            CanRescue => self.can_rescue(actor),
            CanFollowUp => {
                self.can_act(actor) && !self.units[actor].modifiers.restricted(Permission::FollowUp)
            }
            EventSourceIsEnemy | EventSourceInTeam => source_unit.is_some_and(|i| {
                !self.is_opening_event(i) && same_team(i) == matches!(condition, EventSourceInTeam)
            }),
            CurrentActorInTeam => self
                .extra_turns
                .last()
                .map(|turn| turn.owner)
                .or_else(|| self.turn.map(|turn| self.axes[turn.axis()].unit()))
                .is_some_and(same_team),
            TurnRosterSpentAtLeast { amount } => self
                .extra_turns
                .last()
                .map(|turn| turn.roster_spent)
                .or_else(|| self.turn.map(|_| self.natural_roster_spent))
                .is_some_and(|spent| spent >= *amount),
            AlliedSource { row } => self.source_character_or_sprite().is_some_and(|i| {
                let unit = &self.units[i];
                !self.is_opening_event(i) && same_team(i) && row.is_none_or(|r| unit.on_row(r))
            }),
            OwnerHasModifier { id, target }
                if matches!(target, Target::AllEnemies | Target::EnemyAuraRecipients) =>
            {
                let key = self.modifier_index.resolve(id);
                self.any_status_target(actor, target, |_, unit| {
                    key.is_some_and(|key| unit.modifiers.has_source(key, actor))
                })?
            }
            OwnerHasModifier { id, target } => {
                let unit = match target {
                    Target::EventSource => self.source_character_or_sprite(),
                    _ => Some(self.expression_target(actor, *target)?),
                };
                unit.is_some_and(|i| {
                    let owner = self.memosprite_owner(i).unwrap_or(i);
                    self.modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.units[owner].modifiers.has_source(key, actor))
                })
            }
            EventResourceInTeam => matches!(self.event.change,
                EventResult::Resource { side, .. } if side == self.side(actor)),
            EventSourceIsTeammate => source_unit.is_some_and(|i| i != actor && same_team(i)),
            AfterFirstWave => self.wave > 0,
            HasSelectableEnemy => self.has_selectable_enemy(actor),
            HasLivingEnemy => self.has_living_enemy(actor),
            ElationPromoted => self.elation_promoted(actor),
            HasAhaMoment => self.rules().aha_moment.is_some(),
            ExtraTurn => self.in_extra_turn(actor),
            HasBanger => self.banger(actor) > 0.,
            AbilityTargetIsSelf => self.ability_target()? == Some(actor),
            CanFundFollowUp {
                action,
                available,
                cost,
            } => {
                let spec = &self.units[actor].spec;
                let id = State::<F>::follow_up_index(
                    &spec.actions,
                    spec.rule_id,
                    action,
                    "reserved follow-up",
                )?;
                if *cost == 0 {
                    return Err(format!("invalid follow-up reservation {action:?}"));
                }
                let queued = self.pending.follow_ups(actor, id).count();
                self.evaluate(actor, available)? >= (queued + 1) as f64 * f64::from(*cost)
            }
            HasPendingReplay => self
                .action_caster()
                .is_some_and(|i| self.pending.has_pending_replay(i)),
            HasElationSkill { target } => self.any_status_target(actor, target, |state, u| {
                state.elation_skill(u.spec.rule_id).is_some()
            })?,
            IsFreeUltimate => self
                .current_action
                .is_some_and(|a| a.mode == CastMode::FreeUltimate),
            AbilityTargetHasWeakness { element } => {
                let target = self.ability_target()?;
                self.target_has_weakness(target, *element, "ability")?
            }
            ToughnessBroken { target } => self
                .condition_unit(actor, target, "toughness_broken")?
                .is_some_and(|i| self.units[i].toughness_broken),
            IsTurnOwner { target } => self
                .condition_unit(actor, target, "is_turn_owner")?
                .and_then(|id| self.effect_axis(id, *target))
                .is_some_and(|axis| self.is_turn_axis(axis)),
            CanAct { target } => self
                .condition_unit(actor, target, "can_act")?
                .is_some_and(|i| self.can_act(i)),
            HasStatusKind { target, kind } => self
                .condition_unit(actor, target, "has_status_kind")?
                .is_some_and(|i| self.has_status_kind(i, *kind)),
            IncomingFollowUp => match self.event.change {
                EventResult::PendingDamage { .. } | EventResult::Damage(_) => self
                    .event
                    .hit_type()
                    .is_some_and(super::HitType::is_follow_up),
                // 受击前还没有命中记录，按本击的来源和类别判断。
                _ => self.event.source.is_some_and(|source| {
                    self.classify_hit(source, self.source_attack_type(source))
                        .is_follow_up()
                }),
            },
            OtherAlliedSummonAction => self.action_caster().is_some_and(|caster| {
                same_team(caster)
                    && (self.memosprite_owner(caster).is_some()
                        || (caster != actor && self.acting_unit().is_none()))
            }),
            OwnSummonTurn => self.turn.is_some_and(|turn| {
                let axis = &self.axes[turn.axis()];
                matches!(axis.kind, AxisKind::Summon { owner, .. } if owner == actor)
            }),
            GroupHitOwnedModifier { id, follow_up } => {
                self.finished_hit_list().is_some()
                    && self.modifier_index.resolve(id).is_some_and(|key| {
                        self.attack.group_marks.contains(&(actor, key, *follow_up))
                    })
            }
            TeammateAttackHitModifier { id } | FrontAttackHitModifier { id } => {
                let eligible = if matches!(condition, TeammateAttackHitModifier { .. }) {
                    self.finished_hit_list().is_some()
                        && self
                            .attack
                            .owner
                            .is_some_and(|owner| owner != actor && same_team(owner))
                } else {
                    self.current_summon.is_none()
                        && self
                            .attack
                            .owner
                            .is_some_and(|owner| self.units[owner].on_row(BattleRow::Front))
                        && self.finished_attack_recipients(actor).is_some()
                };
                eligible
                    && self
                        .modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.attack.hit_modifiers.contains(&key))
            }
            PhasingEnemyHasModifier { id } => self.modifier_index.resolve(id).is_some_and(|key| {
                self.pending_phases.iter().any(|&i| {
                    let unit = &self.units[i];
                    !same_team(i) && unit.modifiers.contains(key)
                })
            }),
            HasModifier { id, target } => {
                let key = self.modifier_index.resolve(id);
                self.any_status_target(actor, target, |_, unit| {
                    key.is_some_and(|id| unit.modifiers.contains(id))
                })?
            }
            HasOwnDot { target } => {
                let id = self.expression_target(actor, *target)?;
                self.units[id]
                    .modifiers
                    .instances_from(Some(actor))
                    .any(|m| m.dot_element().is_some())
            }
            AssistSkill => self.casting_assist(),
            CanSummonEnemy { capacity } => self.enemy_reserve(actor, *capacity, None)?.is_some(),
            CanSummonEnemyAt { reserve, capacity } => self
                .enemy_reserve(actor, *capacity, Some(*reserve))?
                .is_some(),
            ActionKind { kind } => self.current_action.is_some_and(|a| a.kind == *kind),
            CopiedAction => self.current_action.is_some_and(|a| a.is_copy()),
            ExtraSkill => self.current_action.is_some_and(|a| a.mode.is_extra_skill()),
            HasShield { target, key } => self.any_status_target(actor, target, |state, unit| {
                unit.shields.has(actor, *key)
                    || (unit.alive() && state.team_shields[usize::from(unit.ally)].has(actor, *key))
            })?,
            AttackedWithShield { key } => {
                matches!(self.event.change, EventResult::Received(_, _))
                    && event_target
                        .is_some_and(|i| self.attack.hit_shields.contains(&(i, actor, *key)))
            }
            RemovedModifier { id } => matches!(
                self.event.change, EventResult::RemovedModifier(key)
                    if self.modifier_index[key].name == id.as_str()
            ),
            RemovedModifierGroup { group } => matches!(
                self.event.change, EventResult::RemovedModifier(key)
                    if self.modifier_index[key].definition.is_some_and(|d|
                        d.stack_mode == crate::modifiers::StackMode::ReplaceGroup(*group))
            ),
            AppliedModifier { id } => matches!(
                self.event.change, EventResult::AppliedModifier { key, .. }
                    if self.modifier_index[key].name == id.as_str()
            ),
            AppliedModifierGroup { group } => matches!(
                self.event.change, EventResult::AppliedModifier { key, .. }
                    if self.modifier_index[key].definition.is_some_and(|d|
                        d.stack_mode == crate::modifiers::StackMode::ReplaceGroup(*group))
            ),
            ShieldKey { key } => {
                matches!(self.event.change, EventResult::Shield {key: Some(k),..} if k==*key)
            }
            EventHpBelow { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("event HP threshold must be in [0, 1]".into());
                }
                let i = event_target.ok_or("HP threshold requires event target")?;
                let unit = &self.units[i];
                unit.hp < unit.health.max_hp * fraction
            }
            EventFlag { flag } => self.event.matches(actor, *flag),
            TriggeredBlockDamage => matches!(
                self.reaction,
                Some(Reaction::Received { blocked: true, .. })
            ),
            HitAttackType { attack_type } => self
                .event
                .hit_type()
                .is_some_and(|kind| kind.matches(*attack_type)),
        })
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 属性削韧和显式弱点条件要求提供自然弱点，覆盖全部弱点时可直接判定。
    pub(super) fn target_has_weakness(
        &self,
        target: Option<UnitId>,
        element: Element,
        scope: &str,
    ) -> Result<bool, String> {
        let Some(target) = target.filter(|&index| self.units[index].alive()) else {
            return Ok(false);
        };
        if self.weakness_override(target).is_some() {
            return Ok(true);
        }
        let id = self.rule_id(target);
        let natural = self
            .natural_weaknesses(target)
            .ok_or_else(|| format!("missing natural weaknesses for {scope} target {id:?}"))?;
        Ok(self.matches_weakness(target, element, natural))
    }
}
