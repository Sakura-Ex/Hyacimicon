//! 按建场时检查过的队员下标绑定动作。角色只接收本人的变量和当前命中操作。
use super::*;
use crate::engine::performers::{Control, UnitSignal};
pub(in crate::engine) use crate::model::performers::SkillAttack;
use crate::model::performers::{AttackContext, Counters, ResourceId, UnitContext, Values};

struct ActionContext<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    owner: UnitId,
    action: EffectOrigin<'s>,
    own: bool,
}

impl<F> Values for ActionContext<'_, '_, F> {
    fn counters(&self) -> Option<&Counters> {
        self.state.units[self.owner].counters()
    }
}

impl<F: DamageFormula> UnitContext for ActionContext<'_, '_, F> {
    fn own(&self) -> bool {
        self.own
    }
    fn write(&mut self, slot: ResourceId, value: f64) -> Result<(), String> {
        let i = self.owner;
        if !value.is_finite() {
            return Err(format!(
                "nonfinite {}",
                self.state.units[i].dynamic_values.resource_key(slot)
            ));
        }
        self.state.write_resource(i, i, slot, value)
    }
    fn promoted(&self) -> bool {
        self.state.elation_promoted(self.owner)
    }
    fn points(&self) -> f64 {
        self.state.elation_points(self.owner)
    }
    fn effects(&mut self, effects: &[Effect]) -> Result<(), String> {
        self.state.apply_effects(self.owner, self.action, effects)
    }
}

impl<F: DamageFormula> AttackContext for ActionContext<'_, '_, F> {
    fn alive(&self) -> bool {
        self.state.units[self.owner].alive()
    }
    fn extra_turn(&self) -> bool {
        self.state.in_extra_turn(self.owner)
    }
    fn enemy_count(&mut self) -> Result<usize, String> {
        Ok(self
            .state
            .targets(self.owner, self.action, Target::AllEnemies)?
            .count())
    }
    fn banger(&self) -> f64 {
        self.state.banger(self.owner)
    }
    fn skill_points(&self) -> f64 {
        f64::from(self.state.skill_points()[0])
    }
    fn multiplier(&self, points: f64) -> f64 {
        self.state.elation_multiplier(self.owner, points)
    }
    fn attack_power(&self) -> Result<f64, String> {
        self.state.total(self.owner, Attribute::Attack)
    }
    fn damage_total(&self) -> f64 {
        self.state.attack.snapshot().map_or(0., |s| s.damage_total)
    }
    fn draw(&mut self, min: u32, max: u32) -> Result<u32, String> {
        self.state
            .draw_effect_integer(self.owner, self.action, min, max)
    }
    fn extend_buffs(&mut self) {
        self.state.extend_buffs(self.owner);
    }

    fn random_segment(
        &mut self,
        hit: &mut dyn FnMut(&mut dyn AttackContext) -> Result<(), String>,
    ) -> Result<(), String> {
        let action = self.action;
        let i = self.owner;
        if !self.state.attack_source_current() {
            return Ok(());
        }
        let target = self
            .state
            .targets(i, action, Target::EnemyRandomUniform)?
            .next()
            .ok_or("missing random segment target")?;
        let segment = self.state.begin_segment(action);
        let frame = self.state.target_scope(Some(target), 0);
        self.state.with_target_scope(target, frame, |state| {
            hit(&mut ActionContext {
                state,
                owner: i,
                action,
                own: true,
            })
        })?;
        self.state.end_segment(segment, Some(target))
    }

    fn direct_hit(&mut self, element: Element, base: f64, target: Target) -> Result<(), String> {
        let i = self.owner;
        let action = self.action;
        self.state
            .with_damage_element(i, action, element, AttackType::Direct, |state| {
                state.damage_hits(
                    state.unit_participants(i),
                    action,
                    base,
                    DamageRoll::Normal { can_crit: true },
                    DamageSequence::Attack(target, 1),
                )
            })
    }
    fn elation_hit(&mut self, element: Element, ratio: f64, target: Target) -> Result<(), String> {
        self.state.elation_hit(
            self.state.unit_participants(self.owner),
            self.action,
            element,
            ElationHit::Attack(ratio),
            target,
        )
    }
    fn toughness(
        &mut self,
        element: Element,
        amount: f64,
        break_damage: BreakDamage,
        target: Target,
    ) -> Result<(), String> {
        // 命中内削韧保留结算预算和面板同步。显式子任务由 UnitContext::effects 派发起止。
        self.state.effect_step(|state| {
            check_nonnegative(amount, "invalid elemental toughness parameters")?;
            let mode = Reduction::elemental(element, 0., Some(0.), None, Some(break_damage))?;
            state.reduce_toughness(self.owner, self.action, amount, target, mode)
        })
    }
    fn true_damage_highest_hp(&mut self, amount: f64) -> Result<(), String> {
        let i = self.owner;
        let targets = self.state.targets(i, self.action, Target::AllEnemies)?;
        let Some(victim) = targets.max_by(|&a, &b| {
            self.state.units[a]
                .hp
                .total_cmp(&self.state.units[b].hp)
                .then(b.cmp(&a))
        }) else {
            return Ok(());
        };
        self.state.resolve_true_damage(
            combat::HitSource::unit(self.state.unit_participants(i)),
            victim,
            self.action,
            amount,
        )
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn weakness_override(&self, target: UnitId) -> Option<fn(f64) -> f64> {
        if self.units[target].ally {
            return None;
        }
        self.listeners.performers.weakness
    }

    /// 控制与施放允许退场来源。未指定动作时使用登记的基础欢愉技。
    pub(in crate::engine) fn unit_event<E: UnitSignal + 'a>(
        &mut self,
        action: Option<EffectOrigin<'_>>,
        event: E,
        actor: Option<UnitId>,
    ) -> Result<(), String> {
        let handlers = E::HANDLERS;
        for i in 0..handlers(&self.listeners.performers).len() {
            let (owner, base, handler) = handlers(&self.listeners.performers)[i];
            let own = actor == Some(owner);
            if (E::OWNER_ONLY && !own) || (E::LIVING_ONLY && !self.units[owner].alive()) {
                continue;
            }
            let action = action.unwrap_or(base.into());
            handler.handle(
                &mut ActionContext {
                    state: self,
                    owner,
                    action,
                    own,
                },
                event,
            )?;
        }
        Ok(())
    }

    pub(super) fn control_applied(
        &mut self,
        source: UnitId,
        target: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        self.unit_event(
            Some(action),
            Control {
                source_ally: self.units[source].ally,
                target_ally: self.units[target].ally,
            },
            None,
        )
    }

    pub(super) fn unit_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        attack: SkillAttack,
    ) -> Result<(), String> {
        let skills = self
            .listeners
            .performers
            .personal(actor)
            .special
            .ok_or("missing performer attack owner")?;
        if !self.begin_effect_attack(actor, action)? {
            return Ok(());
        }
        skills.attack(
            &mut ActionContext {
                state: self,
                owner: actor,
                action,
                own: true,
            },
            action.action(),
            attack,
        )
    }

    pub(in crate::engine) fn resume_unit_actions(&mut self) -> Result<(), String> {
        for index in 0..self.listeners.performers.resume.len() {
            let (i, resume) = self.listeners.performers.resume[index];
            let Some((slot, next)) = resume(&self.units[i])? else {
                continue;
            };
            if !self.can_act(i) || !self.has_selectable_enemy(i) {
                continue;
            }
            // 续放回合出队后若又发生清场，下一波可用原进度重新申请。
            if self.request_extra_turn(
                i,
                InsertActionPriority::Chain,
                state::TargetPolicy::ResumeTurn,
            )? {
                self.write_resource(i, i, slot, next)?;
            }
        }
        Ok(())
    }
}
