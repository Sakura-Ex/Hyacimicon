//! 写入动态变量，读取表达式与运行时条件。
use crate::engine::operations::{Targets, ValueContext};
use crate::engine::*;
use crate::expression::Expression;
use crate::variables::VariableId;

impl<F: DamageFormula> State<'_, F> {
    /// 先遮蔽外层同名槽，再装入已经求值的参数。报错时也要恢复外层帧。
    pub(super) fn apply_scoped_effects(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        scope: crate::dynamic_scope::DynamicScope,
        variables: &[(VariableId, f64)],
        effects: &[Effect],
    ) -> Result<(), String> {
        self.dynamic_scopes.push(actor, scope);
        trace!(
            self,
            &format!("{}_scope_enter", scope.name()),
            actor,
            actor,
            action.label()
        );
        let result = variables
            .iter()
            .try_for_each(|&(id, value)| self.dynamic_scopes.set(actor, scope, id, value))
            .and_then(|()| self.apply_effects(actor, action, effects));
        self.dynamic_scopes.pop();
        trace!(
            self,
            &format!("{}_scope_exit", scope.name()),
            actor,
            actor,
            action.label()
        );
        result
    }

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
        let mut targets = match target {
            // 退场回调仍可清理已死亡实例上的变量。
            Target::EventTarget if event_target.is_some_and(|i| !self.units[i].alive()) => {
                Targets::from_iter(event_target)
            }
            // 清理标记时仍能访问刚耗尽一条生命、尚未结算下一阶段的同一敌人。
            Target::EnemyField => self.enemy_field(actor, true),
            Target::SelfUnit if self.can_access_inactive_self(actor) => Targets::one(actor),
            _ => self.targets(actor, action, target)?,
        };
        while let Some(recipient) = targets.next() {
            let amount = self
                .effect_values(actor, action)
                .evaluate(recipient, value)?;
            self.write_dynamic_value(actor, recipient, key, amount)?;
            if matches!(
                value,
                Expression::Constant { .. } | Expression::Event { .. }
            ) {
                return targets
                    .try_for_each(|other| self.write_dynamic_value(actor, other, key, amount));
            }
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
        if self.units[actor].alive() || self.can_access_inactive_self(actor) {
            let amount = self.effect_values(actor, action).evaluate(actor, value)?;
            let slot = self.units[actor].dynamic_values.local_slot(id)?;
            self.write_slot(actor, actor, slot, amount)?;
        }
        Ok(())
    }

    /// 先检查实例键，避免缺键时求值引入无关的目标绑定或读取错误。
    pub(super) fn set_defined_modifier_value(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        variable: &ModifierVariable,
        value: &Expression,
    ) -> Result<(), String> {
        let mut context = self.effect_values(actor, action);
        let (holder, index) = context.modifier_position(actor, variable)?;
        if context.units[holder].modifiers.instances[index]
            .dynamic_values
            .contains_key(&variable.key)
        {
            let amount = context.evaluate(actor, value)?;
            self.units[holder].modifiers.instances[index]
                .dynamic_values
                .insert(variable.key.clone(), amount);
        }
        Ok(())
    }

    /// 读取自身状态和写入变量时，同段归零的施救者仍可检查和扣除救援次数。
    fn can_access_inactive_self(&self, actor: UnitId) -> bool {
        self.pending_responder(actor) || self.keeps_self_state(actor)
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
        Ok(self
            .condition_binding(actor, target, check)?
            .filter(|&i| self.units[i].alive()))
    }

    /// 来源身份可以在单位倒下后继续用于匹配。逐击时只读本次命中的两个单位。
    pub(super) fn condition_binding(
        &mut self,
        actor: UnitId,
        target: &Target,
        check: &str,
    ) -> Result<Option<UnitId>, String> {
        if let Self::Hit(_, hit) = *self {
            return hit.unit(*target).map(Some);
        }
        let unit = self.unit_binding(actor, *target, Some(check))?;
        if *target == Target::ContextTarget && unit.is_none() {
            return Err("context target check used outside a target scope".into());
        }
        Ok(unit)
    }

    /// 按已绑定身份查编号。排期事件在通知前已消费本次排期，仍保有原轴。
    fn target_battle_event_id(
        &mut self,
        actor: UnitId,
        target: Target,
    ) -> Result<Option<u32>, String> {
        let source = match target {
            Target::EventSource => self
                .event
                .summon_skill_axis()
                .map(Source::Axis)
                .or(self.event.source),
            Target::ActionCaster => self
                .casting_summon_axis()
                .map(Source::Axis)
                .or_else(|| self.action_caster().map(Source::Unit)),
            _ => self
                .condition_binding(actor, &target, "battle event id")?
                .map(|unit| {
                    self.effect_axis(unit, target)
                        .map_or(Source::Unit(unit), Source::Axis)
                }),
        };
        Ok(match source {
            Some(Source::Axis(i)) => self.rules().battle_event_id(&self.axes[i].id),
            // 开场事件的执行槽由现有公开身份映射还原成具名实例。
            Some(Source::Unit(unit)) => self.rules().battle_event_id(&self.public_ids.source(unit)),
            None => None,
        })
    }

    /// 仅显式选区允许读取仍在场的濒死候选。攻击者、面板来源和普通目标仍须存活。
    fn status_visible(&self, target: Target, unit: UnitId) -> bool {
        self.units[unit].alive()
            || (target == Target::ContextTarget
                && self
                    .target_context
                    .frame
                    .is_some_and(|frame| frame.include_pending_death)
                && self.pending_target_on_field(unit))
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
        if *target == Target::SelfUnit && self.can_access_inactive_self(actor) {
            return Ok(matches(self, &self.units[actor]));
        }
        let ally = self.units[actor].ally;
        let test = |i: UnitId| matches(self, &self.units[i]);
        Ok(match target {
            // 存活队友和敌方光环接收者即使暂时不可选，状态也仍然有效。
            Target::AllAllies => self.living_side(ally).any(test),
            Target::EnemyAuraRecipients => self.living_side(!ally).any(test),
            Target::AllEnemies => self.active_targets(actor).opponents().any(test),
            Target::ContextTarget if self.target_context.target.is_none() => {
                return Err("context target modifier check used outside a target scope".into());
            }
            _ => self.unit_binding(actor, *target, None)?.is_some_and(|i| {
                let unit = &self.units[i];
                self.status_visible(*target, i)
                    && self.field.members().contains(&i)
                    && matches(self, unit)
            }),
        })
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
        let event_actor = || {
            self.event
                .source
                .and_then(|source| self.source_actor(source))
        };
        let allied_source = || event_actor().filter(|&i| !self.is_opening_event(i) && same_team(i));
        let teammates = || self.field.side(self.units[actor].ally).iter().copied();
        let check_hp = |scope: &str, fraction: &f64| {
            (0.0..=1.0)
                .contains(fraction)
                .then_some(())
                .ok_or_else(|| format!("{scope} HP threshold must be in [0, 1]"))
        };
        Ok(match condition {
            Slowed { target } => {
                self.any_status_target(actor, target, |_, unit| unit.modifiers.slowed())?
            }
            OnBattleSide { target, ally } => self
                .condition_binding(actor, target, "battle side")?
                .is_some_and(|i| !self.is_opening_event(i) && self.units[i].ally == *ally),
            HasAbility { id, target } => self
                .condition_binding(actor, target, "ability owner")?
                .is_some_and(|owner| self.attached_abilities.contains_key(&(owner, id.as_str()))),
            AtTeamPosition {
                target,
                ally,
                row,
                position,
            } => self
                .condition_unit(actor, target, "team position")?
                .is_some_and(|i| self.at_team_position(i, *ally, *row, *position)),
            HasModifierFrom { id, target, source } => {
                let source = self.condition_binding(actor, source, "modifier source")?;
                let lookup = self.modifier_index.resolve(id).zip(source);
                self.any_status_target(actor, target, |_, unit| {
                    lookup.is_some_and(|(id, source)| unit.modifiers.has_source(id, source))
                })?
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
            TargetLife { target, state } => {
                self.condition_binding(actor, target, "target life")?
                    .and_then(|id| self.unit_life_state(id))
                    == Some(*state)
            }
            SameUnit { left, right } => {
                let a = self.condition_unit(actor, left, "left unit")?;
                a.is_some() && a == self.condition_unit(actor, right, "right unit")?
            }
            EnemySummonedBy { summon, summoner } => {
                let Some(owner) = self.condition_unit(actor, summoner, "enemy summoner")? else {
                    return Ok(false);
                };
                self.condition_unit(actor, summon, "summoned enemy")?
                    .and_then(|child| self.enemy_summoner(child))
                    == Some(owner)
            }
            IsCharacter { target } => self
                .condition_unit(actor, target, "character")?
                .is_some_and(|i| self.is_participating_character(i)),
            CharacterIs { target, character } => self
                .condition_unit(actor, target, "character id")?
                .and_then(|i| self.profile(i))
                .is_some_and(|p| p.character == *character),
            BattleEventId { target, id } => {
                let Some(actual) = self.target_battle_event_id(actor, *target)? else {
                    return Ok(false);
                };
                Comparison::Equal.test(f64::from(actual), self.evaluate(actor, id)?)
            }
            PathIs { target, path } => self
                .condition_unit(actor, target, "path")?
                .and_then(|i| self.profile(i))
                .is_some_and(|p| p.path == Some(*path)),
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
            TeamDamageToEnemy => {
                allied_source().is_some()
                    && matches!(
                        self.event.change,
                        EventResult::Damage(_) | EventResult::Received(..)
                    )
                    && event_target.is_some_and(|i| !same_team(i))
            }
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
                check_hp("front", fraction)?;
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
                check_hp("roster", fraction)?;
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
            AlliedSource { row } => {
                allied_source().is_some_and(|i| row.is_none_or(|r| self.units[i].on_row(r)))
            }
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
                    Target::EventSource => event_actor(),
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
                .condition_binding(actor, target, "has_status_kind")?
                .is_some_and(|i| self.status_visible(*target, i) && self.has_status_kind(i, *kind)),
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
            HadModifierBeforeDeath { id, target, source } => {
                self.had_modifier_before_death(actor, id, target, source.as_ref())?
            }
            HasOwnDot { target } => {
                let id = self.expression_target(actor, *target)?;
                let modifiers = &self.units[id].modifiers;
                modifiers.dots().any(|m| m.state.source == actor)
            }
            AssistSkill => self.casting_assist(),
            CanSummonEnemy { capacity } => self.enemy_reserve(actor, *capacity, None)?.is_some(),
            CanSummonEnemyAt { reserve, capacity } => self
                .enemy_reserve(actor, *capacity, Some(*reserve))?
                .is_some(),
            ActionKind { kind } => self.current_action.is_some_and(|a| a.kind == *kind),
            ActionName { name } => self
                .current_action
                .is_some_and(|a| a.definition.id == *name),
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
                check_hp("event", fraction)?;
                let i = event_target.ok_or("HP threshold requires event target")?;
                let unit = &self.units[i];
                unit.hp < unit.health.max_hp * fraction
            }
            EventFlag { flag } => self.event.matches(actor, *flag),
            TriggeredBlockDamage => matches!(
                self.reaction,
                Some(Reaction::Received { blocked: true, .. })
            ),
            DamageTag { tag } => self.event.damage_tag() == Some(*tag),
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
