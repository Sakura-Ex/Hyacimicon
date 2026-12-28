//! 写入动态变量，读取表达式与运行时条件。
use crate::engine::operations::{Targets, ValueContext};
use crate::engine::*;
use crate::expression::{ContextRead, Expression, HitValue, TargetHealthField, TargetValue};
use crate::variables::VariableId;

/// 逐击绑定，不借用外层事件、动作主目标或临时选人结果。
#[derive(Clone, Copy)]
struct HitContext {
    source: combat::DamageSource,
    victim: UnitId,
    stacks: u32,
    base_break_effect: f64,
}

impl HitContext {
    fn unit(self, target: Target) -> Result<UnitId, String> {
        match target {
            Target::SelfUnit => Ok(self.source.actor),
            Target::ContextTarget => Ok(self.victim),
            _ => Err(format!("unsupported hit target {target:?}")),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 常量和当前事件参数在本次写入中共用。属性、生命与变量都属于各自的接收者。
    pub(super) fn set_dynamic_value(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        key: &crate::variables::ValueKey,
        value: &Expression,
        target: Target,
    ) -> Result<(), String> {
        // 退场回调仍可清理已死亡实例上的变量。
        if target == Target::EventTarget {
            if let Some(i) = self
                .event
                .target
                .filter(|&i| !self.units[i.index()].alive())
            {
                let amount = self.effect_values(actor, action).evaluate(i, value)?;
                self.write_dynamic_value(actor, i, key, amount)?;
                return Ok(());
            }
        }
        // 清理标记时仍能访问刚耗尽一条生命、尚未结算下一阶段的同一敌人。
        let mut targets = if target == Target::EnemyField {
            self.enemy_field(actor, true)
        } else {
            self.variable_targets(actor, action, target)?
        };
        let recipients: &[UnitId] = targets.as_mut_slice();
        match value {
            Expression::Constant { .. } | Expression::Event { .. } => {
                if let Some(&first) = recipients.first() {
                    let amount = self.effect_values(actor, action).evaluate(first, value)?;
                    for &recipient in recipients {
                        self.write_dynamic_value(actor, recipient, key, amount)?;
                    }
                }
            }
            _ => {
                for &recipient in recipients {
                    let amount = self
                        .effect_values(actor, action)
                        .evaluate(recipient, value)?;
                    self.write_dynamic_value(actor, recipient, key, amount)?;
                }
            }
        }
        Ok(())
    }

    /// 沿用写入自身的选人规则。求值和限幅成功后才更新槽位，回放记录实际写入量。
    pub(super) fn set_local_variable(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        id: VariableId,
        value: &Expression,
    ) -> Result<(), String> {
        for owner in self.variable_targets(actor, action, Target::SelfUnit)? {
            let amount = self.effect_values(actor, action).evaluate(owner, value)?;
            let slot = self.units[owner.index()].dynamic_values.local_slot(id)?;
            self.write_slot(actor, owner, slot, amount)?;
        }
        Ok(())
    }

    /// 解析变量的写入对象。保命者在同段暂时归零时仍可扣除自己的救援次数。
    fn variable_targets(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        if target == Target::SelfUnit && self.pending_responder(actor) {
            return Ok(Targets::One(Some(actor)));
        }
        self.state_targets(actor, action, target)
    }

    fn source_character_or_sprite(&self) -> Option<UnitId> {
        match self.event.source? {
            Source::Unit(i) => Some(i),
            Source::Axis(i) => match self.axes[i].kind {
                AxisKind::Normal(unit) | AxisKind::Summon { owner: unit, .. } => Some(unit),
                _ => None,
            },
        }
    }

    fn team_damage_to_enemy(&self, actor: UnitId) -> bool {
        let (Some(owner), Some(target), EventResult::Damage(_) | EventResult::Received(_, _)) = (
            self.source_character_or_sprite(),
            self.event.target,
            self.event.change,
        ) else {
            return false;
        };
        let team = self.units[actor.index()].ally;
        !self.is_opening_event(owner)
            && self.units[owner.index()].ally == team
            && self.units[target.index()].ally != team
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
        Ok(index.filter(|i| self.units[i.index()].alive()))
    }

    fn any_status_target(
        &mut self,
        actor: UnitId,
        target: &Target,
        matches: impl Fn(&Self, &state::CombatUnit<'_>) -> bool,
    ) -> Result<bool, String> {
        // 同段分摊的施救者可以在本人获救前查询待消费的状态。
        if *target == Target::SelfUnit
            && (self.pending_responder(actor)
                || self.away_during_form(actor)
                || self.units[actor.index()].pending_zero && self.event.target == Some(actor))
        {
            return Ok(matches(self, &self.units[actor.index()]));
        }
        let context = if *target == Target::ContextTarget {
            Some(
                self.target_context
                    .target
                    .ok_or("context target modifier check used outside a target scope")?,
            )
        } else {
            None
        };
        let primary = match target {
            Target::AbilityTarget | Target::AbilityTargetMemosprite => {
                self.condition_unit(actor, target, "modifier")?
            }
            _ => None,
        };
        Ok(self.field.members().iter().any(|&i| {
            let u = &self.units[i.index()];
            let selected = match target {
                Target::SelfUnit => i == actor,
                Target::OwnedMemosprite => Some(i) == self.owned_memosprite(actor),
                Target::AbilityTarget | Target::AbilityTargetMemosprite => Some(i) == primary,
                Target::MemospriteOwner => Some(i) == self.memosprite_owner(actor),
                Target::ActionCaster => Some(i) == self.action_caster(),
                Target::EventSource => Some(i) == self.event.source.and_then(Source::unit),
                Target::EventTarget => Some(i) == self.event.target,
                Target::ContextTarget => Some(i) == context,
                // 持有状态的存活队友即使暂时不可选，状态也仍然有效。
                Target::AllAllies => u.ally == self.units[actor.index()].ally,
                Target::AllEnemies => self.is_primary_enemy(actor, i),
                Target::EnemyAuraRecipients => u.ally != self.units[actor.index()].ally,
                _ => false,
            };
            selected && u.alive() && matches(self, u)
        }))
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn hit_value(
        &self,
        source: combat::DamageSource,
        victim: UnitId,
        stacks: u32,
        base_break_effect: f64,
        value: &Expression,
    ) -> Result<f64, String> {
        self.evaluate_hit(
            HitContext {
                source,
                victim,
                stacks,
                base_break_effect,
            },
            value,
        )
    }

    fn evaluate_hit(&self, hit: HitContext, value: &Expression) -> Result<f64, String> {
        let combat::DamageSource { actor, panel } = hit.source;
        let statuses = &self.units[hit.victim.index()].modifiers;
        // 属性转化走普通表达式入口，不能回读命中加成。沿用属性自身的循环检查。
        let attribute = |_: &(), stat, read| match stat {
            Attribute::Speed | Attribute::CritDamage => {
                self.evaluate(panel, &Expression::Attribute { stat, read })
            }
            Attribute::BreakEffect => Ok(hit.base_break_effect
                + self.evaluate(panel, &Expression::Attribute { stat, read })?),
            _ => Err(format!("unsupported hit attribute {stat:?}")),
        };
        value.evaluate_bound(
            &mut (),
            &|_, variable| match variable {
                crate::expression::VariableRef::Scoped(..) => Ok(None),
                _ => Err("variables unavailable in hit bonus".into()),
            },
            &attribute,
            None,
            &|_, read| match read {
                ContextRead::Event(_) => Err("events unavailable in hit bonus".into()),
                ContextRead::Condition(c) => Ok(f64::from(
                    ValueContext::Query(self).condition_in(actor, c, Some(hit))?,
                )),
                ContextRead::Hit(field) => Ok(match field {
                    HitValue::Stacks => f64::from(hit.stacks),
                    HitValue::DebuffCount => self.debuff_count(hit.victim) as f64,
                    HitValue::DotCount => statuses
                        .instances
                        .iter()
                        .filter(|m| m.dot_element().is_some())
                        .count() as f64,
                    HitValue::Imprisoned => {
                        f64::from(statuses.instances.iter().any(|m| m.imprisoned()))
                    }
                    HitValue::DefenseDown => f64::from(statuses.defense_down()),
                    HitValue::MarkedByAttacker(group) => f64::from(
                        statuses
                            .group(group)
                            .is_some_and(|m| m.state.source == actor),
                    ),
                    HitValue::WeaknessByAttacker => f64::from(
                        statuses
                            .instances_from(Some(actor))
                            .any(|m| !self.modifier_index[m.state.id].weaknesses.is_empty()),
                    ),
                }),
            },
            &|_, read| match read {
                TargetValue::Health(target, field) => {
                    let unit = &self.units[hit.unit(target)?.index()];
                    Ok(match field {
                        TargetHealthField::Hp => unit.hp,
                        TargetHealthField::MaxHp => unit.health.max_hp,
                        _ => return Err("unsupported hit health field".into()),
                    })
                }
                TargetValue::Energy(target) => Ok(self.units[hit.unit(target)?.index()].energy),
                TargetValue::MaxEnergy(target) => {
                    Ok(self.units[hit.unit(target)?.index()].spec.max_energy)
                }
                TargetValue::WeaknessCount(target) => {
                    Ok(f64::from(self.weakness_count(hit.unit(target)?)))
                }
                _ => Err("unsupported target expression in hit bonus".into()),
            },
        )
    }
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    fn status_matches(
        &mut self,
        actor: UnitId,
        hit: Option<HitContext>,
        target: &Target,
        matches: impl Fn(&state::CombatUnit<'_>) -> bool,
    ) -> Result<bool, String> {
        match hit {
            Some(hit) => Ok(matches(&self.units[hit.unit(*target)?.index()])),
            None => self.any_status_target(actor, target, |_, unit| matches(unit)),
        }
    }

    /// 读取当前动作和命中上下文，短路计算条件树。
    pub(super) fn condition(
        &mut self,
        actor: UnitId,
        condition: &Condition,
    ) -> Result<bool, String> {
        self.condition_in(actor, condition, None)
    }

    fn condition_in(
        &mut self,
        actor: UnitId,
        condition: &Condition,
        hit: Option<HitContext>,
    ) -> Result<bool, String> {
        Ok(match condition {
            Condition::Slowed { target } => {
                self.status_matches(actor, hit, target, |unit| unit.modifiers.slowed())?
            }
            Condition::HasModifierGroup { group, target } => {
                self.status_matches(actor, hit, target, |unit| unit.modifiers.group(*group).is_some())?
            }
            Condition::HasDot { element, target } => {
                self.status_matches(actor, hit, target, |unit| unit.modifiers.has_dot(*element))?
            }
            Condition::Compare {
                left,
                comparison,
                right,
            } => {
                let mut eval = |value: &Expression| match hit {
                    Some(hit) => self.evaluate_hit(hit, value),
                    None => self.evaluate(actor, value),
                };
                comparison.test(eval(left)?, eval(right)?)
            }
            Condition::Not { condition } => !self.condition_in(actor, condition, hit)?,
            Condition::All { conditions } => {
                let mut yes = true;
                for c in conditions {
                    if !self.condition_in(actor, c, hit)? {
                        yes = false;
                        break;
                    }
                }
                yes
            }
            Condition::Any { conditions } => {
                let mut yes = false;
                for c in conditions {
                    if self.condition_in(actor, c, hit)? {
                        yes = true;
                        break;
                    }
                }
                yes
            }
            Condition::ContextTargetHasWeakness { element } => {
                let target = hit.map(|h| h.victim).or(self.target_context.target)
                    .ok_or("context target weakness used outside a target scope")?;
                self.target_has_weakness(Some(target), *element, "context")?
            }
            // 其余条件依赖普通效果上下文，禁止命中规则隐式读取。
            _ if hit.is_some() => return Err("unsupported condition in hit bonus".into()),
            Condition::OwnedSprite{target}=>self.condition_unit(actor,target,"owned sprite")?.is_some_and(|i|self.memosprite_owner(i)==Some(actor)),
            Condition::IsSprite{target}=>self.condition_unit(actor,target,"sprite")?.is_some_and(|i|self.memosprite_owner(i).is_some()),
            Condition::SameUnit{left,right}=>{let a=self.condition_unit(actor,left,"left unit")?;a.is_some() && a==self.condition_unit(actor,right,"right unit")?},
            Condition::IsCharacter{target}=>self.condition_unit(actor,target,"character")?.is_some_and(|i|self.is_participating_character(i)),
            Condition::CharacterIs{target,character}=>self.condition_unit(actor,target,"character id")?.and_then(|i|self.profile(i)).is_some_and(|p|p.character==*character),
            Condition::SharesPath{target}=>self.condition_unit(actor,target,"path")?.is_some_and(|i|self.is_participating_character(i) && self.profile(i).and_then(|p|p.path).is_some_and(|p|self.path_count(i,p)>=2)),
            Condition::IsOpener{target}=>self.condition_unit(actor,target,"opener")?.and_then(|i|self.profile(i)).is_some_and(|p|p.opener),
            Condition::CombatElement { target, element } => {
                let unit = self.expression_target(actor, *target)?;
                self.profile_element(unit)? == *element
            }
            Condition::MatchesSourceWeakness { target } => {
                let unit = self.condition_unit(actor, target, "weakness")?;
                self.target_has_weakness(unit, self.profile_element(actor)?, "source")?
            }
            Condition::Audience{audience}=>self.current_audience()==Some(*audience),
            Condition::EnhancedBasic=>self.current_enhanced_basic(),
            Condition::SkillTargetsSelf => self.skill_targets_ally(actor)?,
            Condition::AbilityTargetIsMemosprite => self.ability_target()?.is_some_and(|i| {
                self.units[i.index()].alive() && self.memosprite_owner(i).is_some()
            }),
            Condition::HasSummon { target } => {
                let owner = self.expression_target(actor, *target)?;
                self.units[owner.index()].alive()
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
                            .any(|&i| self.units[i.index()].ally != self.units[actor.index()].ally)
                    })
            }
            Condition::AttackHitBrokenEnemy | Condition::AttackHitDefenseDownEnemy => {
                let broken = matches!(condition, Condition::AttackHitBrokenEnemy);
                self.finished_attack_recipients(actor).is_some_and(|targets| {
                    targets.iter().any(|&id| {
                        let target = &self.units[id.index()];
                        target.ally != self.units[actor.index()].ally
                            && if broken { target.toughness_broken } else { target.modifiers.defense_down() }
                    })
                })
            }
            Condition::AttackIncludesFollowUp => {
                self.finished_hit_list().is_some() && self.attack.any_insert_hit
            }
            Condition::AllyAttackHitEnemy => self.ally_attack_hit_enemy(actor),
            Condition::EnemyAttackHitFront => {
                matches!(self.reaction, Some(Reaction::FrontAttacked))
                    && self.units[actor.index()].ally
                    && self.finished_hit_list().is_some()
            }
            Condition::EnemyAttackHitFrontCharacter => {
                self.event
                    .source
                    .and_then(Source::unit)
                    .is_some_and(|i| !self.units[i.index()].ally)
                    && self.units[actor.index()].ally
                    && self.finished_hit_list().is_some_and(|targets| {
                        targets.iter().any(|&i| {
                            self.is_participating_character(i)
                                && self.units[i.index()].on_row(BattleRow::Front)
                        })
                    })
            }
            Condition::AttackHitSelf => self
                .finished_hit_list()
                .is_some_and(|targets| targets.contains(&actor)),
            Condition::AttackFromOtherUnit => {
                self.finished_hit_list().is_some()
                    && self
                        .attack
                        .owner
                        .is_some_and(|owner| owner != actor && !self.is_opening_event(owner))
            }
            Condition::DotElement { element } => {
                self.event.damage().and_then(|d| d.dot_element) == Some(*element)
            }
            Condition::EventTargetHasDot { element } => self
                .event
                .target
                .is_some_and(|i| self.units[i.index()].modifiers.has_dot(*element)),
            Condition::EventSourceOnRow { row, roster_only } => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    (!*roster_only || self.is_participating_character(i))
                        && self.units[i.index()].on_row(*row)
                })
            }
            Condition::ContextTargetIsCharacter => self
                .target_context.target
                .is_some_and(|i| self.is_participating_character(i)),
            Condition::EventTargetIsCharacter => self
                .event
                .target
                .is_some_and(|i| self.is_participating_character(i)),
            Condition::EventTargetElite => self.event.target.is_some_and(|i| {
                let unit = &self.units[i.index()];
                !unit.ally && self.elite_or_boss(unit.spec.rule_id)
            }),
            Condition::EventTargetBoss => self.event.target.is_some_and(|i| {
                let unit = &self.units[i.index()];
                !unit.ally && self.is_boss(unit.spec.rule_id)
            }),
            Condition::InAction => self.current_action.is_some(),
            Condition::IsNormalEnemy { target } => {
                self.any_status_target(actor, target, |state, unit| {
                    !unit.ally && !state.elite_or_boss(unit.spec.rule_id)
                })?
            }
            Condition::HasDispellableDebuff { target } => {
                self.any_status_target(actor, target, |state, unit| {
                    unit.modifiers.instances.iter().any(|m| {
                        super::control::dispellable(m, StatusKind::Debuff, &state.modifier_index)
                    })
                })?
            }
            Condition::EventTargetInTeam => self
                .event
                .target
                .is_some_and(|i| self.units[i.index()].ally == self.units[actor.index()].ally),
            Condition::EventTargetOnRow { row } => self
                .event
                .target
                .is_some_and(|i| self.units[i.index()].on_row(*row)),
            Condition::ContextTargetIsEventSource => {
                let target = self.target_context.target.ok_or("missing scoped target")?;
                self.event.source.and_then(Source::unit) == Some(target)
            }
            Condition::FrontHpAtMost { fraction } | Condition::LivingFrontHpAtMost { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("front HP threshold must be in [0, 1]".into());
                }
                let all_living = matches!(condition, Condition::LivingFrontHpAtMost { .. });
                self.field
                    .side(self.units[actor.index()].ally)
                    .iter()
                    .any(|&i| {
                        let unit = &self.units[i.index()];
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
                self.field
                    .side(self.units[actor.index()].ally)
                    .iter()
                    .any(|&i| {
                        let unit = &self.units[i.index()];
                        self.roster_on_row(i, *row)
                            && (*include_unselectable || self.selectable(actor, i))
                            && comparison.test(unit.hp, unit.health.max_hp * fraction)
                    })
            }
            Condition::CanRescue => self.can_rescue(actor),
            Condition::CanFollowUp => {
                self.can_act(actor)
                    && !self.units[actor.index()]
                        .modifiers
                        .restricted(Permission::FollowUp)
            }
            Condition::EventSourceIsEnemy => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    !self.is_opening_event(i)
                        && self.units[i.index()].ally != self.units[actor.index()].ally
                })
            }
            Condition::CurrentActorInTeam => self
                .extra_turns
                .last()
                .map(|turn| turn.owner)
                .or_else(|| self.turn.map(|turn| self.axes[turn.axis()].unit()))
                .is_some_and(|i| self.units[i.index()].ally == self.units[actor.index()].ally),
            Condition::TurnRosterSpentAtLeast { amount } => self
                .extra_turns
                .last()
                .map(|turn| turn.roster_spent)
                .or_else(|| self.turn.map(|_| self.natural_roster_spent))
                .is_some_and(|spent| spent >= *amount),
            Condition::AlliedSource { row } => self.source_character_or_sprite().is_some_and(|i| {
                let unit = &self.units[i.index()];
                !self.is_opening_event(i)
                    && unit.ally == self.units[actor.index()].ally
                    && row.is_none_or(|r| unit.on_row(r))
            }),
            Condition::OwnerHasModifier { id, target }
                if matches!(target, Target::AllEnemies | Target::EnemyAuraRecipients) =>
            {
                let key = self.modifier_index.resolve(id);
                self.any_status_target(actor, target, |_, unit| {
                    key.is_some_and(|key| unit.modifiers.has_source(key, actor))
                })?
            }
            Condition::OwnerHasModifier { id, target } => {
                let unit = match target {
                    Target::EventSource => self.source_character_or_sprite(),
                    _ => Some(self.expression_target(actor, *target)?),
                };
                unit.is_some_and(|i| {
                    let owner = self.memosprite_owner(i).unwrap_or(i);
                    self.modifier_index.resolve(id).is_some_and(|key| {
                        self.units[owner.index()].modifiers.has_source(key, actor)
                    })
                })
            }
            Condition::EventResourceInTeam => matches!(self.event.change,
                EventResult::Resource { side, .. } if side == self.side(actor)),
            Condition::EventSourceInTeam => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    !self.is_opening_event(i)
                        && self.units[i.index()].ally == self.units[actor.index()].ally
                })
            }
            Condition::EventSourceIsTeammate => {
                self.event.source.and_then(Source::unit).is_some_and(|i| {
                    i != actor && self.units[i.index()].ally == self.units[actor.index()].ally
                })
            }
            Condition::AfterFirstWave => self.wave > 0,
            Condition::HasSelectableEnemy => self.has_selectable_enemy(actor),
            Condition::HasLivingEnemy => self.has_living_enemy(actor),
            Condition::ElationPromoted => self.elation_promoted(actor),
            Condition::HasAhaMoment => self.input.mechanics.aha_moment.is_some(),
            Condition::ExtraTurn => self.in_extra_turn(actor),
            Condition::HasBanger => self.banger(actor) > 0.,
            Condition::AbilityTargetIsSelf => self.ability_target()? == Some(actor),
            Condition::CanFundFollowUp {
                action,
                available,
                cost,
            } => {
                let spec = &self.units[actor.index()].spec;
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
            Condition::HasPendingReplay => self
                .action_caster()
                .is_some_and(|i| self.pending.has_pending_replay(i)),
            Condition::HasElationSkill { target } => {
                self.any_status_target(actor, target, |state, u| {
                    state.elation_skill(u.spec.rule_id).is_some()
                })?
            }
            Condition::IsFreeUltimate => self
                .current_action
                .is_some_and(|a| a.mode == CastMode::FreeUltimate),
            Condition::AbilityTargetHasWeakness { element } => {
                let target = self.ability_target()?;
                self.target_has_weakness(target, *element, "ability")?
            }
            Condition::ToughnessBroken { target } => self
                .condition_unit(actor, target, "toughness_broken")?
                .is_some_and(|i| self.units[i.index()].toughness_broken),
            Condition::IsTurnOwner { target } => self
                .condition_unit(actor, target, "is_turn_owner")?
                .and_then(|id| self.effect_axis(id, *target))
                .is_some_and(|axis| self.is_turn_axis(axis)),
            Condition::CanAct { target } => self
                .condition_unit(actor, target, "can_act")?
                .is_some_and(|i| self.can_act(i)),
            Condition::HasStatusKind { target, kind } => self
                .condition_unit(actor, target, "has_status_kind")?
                .is_some_and(|i| self.has_status_kind(i, *kind)),
            Condition::IncomingFollowUp if matches!(self.event.change, EventResult::PendingDamage { .. } | EventResult::Damage(_)) =>
                self.event.hit_type().is_some_and(|kind| kind.is_follow_up()),
            // BeforeGroupHit 早于逐命中事件，此时使用正在计算的攻击。
            Condition::IncomingFollowUp => self.event.source.is_some_and(|source| {
                let original = self.source_attack_type(source);
                original == AttackType::Insert
                    || self.source_character_or_sprite().is_some_and(|i| {
                        self.implicit_follow_up(i)
                            || self.regarded_hit_attack_type(i, original) == Some(AttackType::Insert)
                    })
            }),
            Condition::OtherAlliedSummonAction => self.action_caster().is_some_and(|caster| {
                self.units[caster.index()].ally == self.units[actor.index()].ally
                    && (self.memosprite_owner(caster).is_some()
                        || (caster != actor && self.acting_unit().is_none()))
            }),
            Condition::OwnSummonTurn => self.turn.is_some_and(|turn| {
                matches!(self.axes[turn.axis()].kind, AxisKind::Summon { owner, .. } if owner == actor)
            }),
            Condition::GroupHitOwnedModifier { id, follow_up } => {
                self.finished_hit_list().is_some()
                    && self.modifier_index.resolve(id).is_some_and(|key| {
                        self.attack.group_marks.contains(&(actor, key, *follow_up))
                    })
            }
            Condition::TeammateAttackHitModifier { id } => {
                self.finished_hit_list().is_some()
                    && self.attack.owner.is_some_and(|owner| {
                        owner != actor
                            && self.units[owner.index()].ally == self.units[actor.index()].ally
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
                        .is_some_and(|owner| self.units[owner.index()].on_row(BattleRow::Front))
                    && self.finished_attack_recipients(actor).is_some()
                    && self
                        .modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.attack.hit_modifiers.contains(&key))
            }
            Condition::PhasingEnemyHasModifier { id } => {
                self.modifier_index.resolve(id).is_some_and(|key| {
                    self.pending_phases.iter().any(|&i| {
                        let unit = &self.units[i.index()];
                        unit.ally != self.units[actor.index()].ally && unit.modifiers.contains(key)
                    })
                })
            }
            Condition::HasModifier { id, target } => {
                let key = self.modifier_index.resolve(id);
                self.any_status_target(actor, target, |_, unit| {
                    key.is_some_and(|id| unit.modifiers.contains(id))
                })?
            }
            Condition::HasOwnDot{target}=>{
                let id=self.expression_target(actor,*target)?;
                self.units[id.index()].modifiers.instances.iter().any(|m|m.state.source==actor && m.dot_element().is_some())
            }
            Condition::AssistSkill=>self.casting_assist(),
            Condition::CanSummonEnemy { capacity } => {
                self.enemy_reserve(actor, *capacity, None)?.is_some()
            }
            Condition::CanSummonEnemyAt { reserve, capacity } => {
                self.enemy_reserve(actor, *capacity, Some(*reserve))?.is_some()
            }
            Condition::ActionKind { kind } => self.current_action.is_some_and(|a| a.kind == *kind),
            Condition::CopiedAction => self.current_action.is_some_and(|a| a.is_copy()),
            Condition::ExtraSkill => self.current_action.is_some_and(|a| a.mode.is_extra_skill()),
            Condition::HasShield { target, key } => {
                self.any_status_target(actor, target, |state, unit| {
                    unit.shields.has(actor, *key)
                        || (unit.alive() && state.team_shields[usize::from(unit.ally)].has(actor, *key))
                })?
            }
            Condition::AttackedWithShield { key } => {
                matches!(self.event.change, EventResult::Received(_, _))
                    && self
                        .event
                        .target
                        .is_some_and(|i| self.attack.hit_shields.contains(&(i, actor, *key)))
            }
            Condition::RemovedModifier { id } => matches!(
                self.event.change, EventResult::RemovedModifier(key)
                    if self.modifier_index[key].name == id.as_str()
            ),
            Condition::RemovedModifierGroup { group } => matches!(
                self.event.change, EventResult::RemovedModifier(key)
                    if self.modifier_index[key].definition.is_some_and(|d|
                        d.stack_mode == crate::modifiers::StackMode::ReplaceGroup(*group))
            ),
            Condition::AppliedModifier { id } => matches!(
                self.event.change, EventResult::AppliedModifier { key, .. }
                    if self.modifier_index[key].name == id.as_str()
            ),
            Condition::AppliedModifierGroup { group } => matches!(
                self.event.change, EventResult::AppliedModifier { key, .. }
                    if self.modifier_index[key].definition.is_some_and(|d|
                        d.stack_mode == crate::modifiers::StackMode::ReplaceGroup(*group))
            ),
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
                let unit = &self.units[i.index()];
                unit.hp < unit.health.max_hp * fraction
            }
            Condition::EventFlag { flag } => self.event.matches(actor, *flag),
            Condition::TriggeredBlockDamage => matches!(
                self.reaction,
                Some(Reaction::Received { blocked: true, .. })
            ),
            Condition::HitAttackType { attack_type } =>
                self.event.hit_type().is_some_and(|kind| kind.matches(*attack_type)),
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
        let Some(target) = target.filter(|&index| self.units[index.index()].alive()) else {
            return Ok(false);
        };
        if self.weakness_override(target).is_some() {
            return Ok(true);
        }
        let id = self.units[target.index()].spec.rule_id;
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(&id)
            .ok_or_else(|| format!("missing natural weaknesses for {scope} target {id:?}"))?;
        Ok(self.matches_weakness(target, element, natural))
    }
}
