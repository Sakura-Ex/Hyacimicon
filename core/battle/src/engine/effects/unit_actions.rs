//! 按建场时检查过的队员下标绑定动作。角色只接收本人的变量和当前命中操作。
use super::*;
use crate::engine::performers::{
    Banger, BangerExpired, Cast, Control, Energy, Index, Punchlines, Reactions, Spent,
};
pub(in crate::engine) use crate::model::performers::SkillAttack;
use crate::model::performers::{AttackContext, UnitContext, Values};
use crate::model::performers::{Counters, ResourceId};
/// 事件来源和存活要求由引擎控制，角色处理器只能操作登记实例。
pub(in crate::engine) enum Audience {
    Caster,
    Living,
    LivingOwner,
    All,
}

/// 处理器与筛选条件随事件类型确定，避免把施放和控制误当成普通存活事件。
pub(in crate::engine) trait UnitSignal: Copy {
    const AUDIENCE: Audience;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self>;
}
impl UnitSignal for Cast {
    const AUDIENCE: Audience = Audience::Caster;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.unit_cast
    }
}
impl UnitSignal for Banger {
    const AUDIENCE: Audience = Audience::LivingOwner;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.banger
    }
}
impl UnitSignal for Energy {
    const AUDIENCE: Audience = Audience::LivingOwner;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.energy
    }
}
impl UnitSignal for BangerExpired {
    const AUDIENCE: Audience = Audience::Living;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.banger_expired
    }
}
impl UnitSignal for Punchlines {
    const AUDIENCE: Audience = Audience::Living;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.punchlines
    }
}
impl UnitSignal for Spent {
    const AUDIENCE: Audience = Audience::Living;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.spent
    }
}
impl UnitSignal for Control {
    const AUDIENCE: Audience = Audience::All;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Reactions<'a, Self> {
        &index.control
    }
}

struct ActionContext<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    owner: UnitId,
    action: crate::engine::EffectOrigin<'s>,
    own: bool,
}

impl<F> Values for ActionContext<'_, '_, F> {
    fn counters(&self) -> Option<&Counters> {
        self.state.units[self.owner.index()]
            .dynamic_values
            .bound
            .as_ref()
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
                self.state.units[i.index()]
                    .dynamic_values
                    .resource_key(slot)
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
        self.state.units[self.owner.index()].alive()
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
        f64::from(self.state.sp[0])
    }
    fn multiplier(&self, points: f64) -> f64 {
        self.state.elation_multiplier(self.owner, points)
    }
    fn attack_power(&self) -> Result<f64, String> {
        self.state.total(self.owner, Attribute::Attack)
    }
    fn damage_total(&self) -> f64 {
        self.state.attack.snapshot.map_or(0., |s| s.damage_total)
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
        let target = self
            .state
            .targets(i, action, Target::EnemyRandomUniform)?
            .next()
            .ok_or("missing random segment target")?;
        let segment = self.state.begin_segment();
        let frame = self.state.target_scope(Some(target), 0);
        self.state.with_target_scope(target, frame, |state| {
            hit(&mut ActionContext {
                state,
                owner: i,
                action,
                own: true,
            })
        })?;
        self.state.end_segment_at(i, action, segment, Some(target))
    }

    fn direct_hit(&mut self, element: Element, base: f64, target: Target) -> Result<(), String> {
        let i = self.owner;
        let action = self.action;
        self.state.with_damage_element(
            i,
            action,
            DamageElement::Fixed { element },
            AttackType::Direct,
            |state| state.damage_hits(i, action, base, DamageSequence::Attack(1), true, target),
        )
    }
    fn elation_hit(&mut self, element: Element, ratio: f64, target: Target) -> Result<(), String> {
        self.state.elation_hit(
            self.owner,
            self.action,
            element,
            ratio,
            DamageSequence::Attack(1),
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
        // 同一击内直接削韧。效果列表会在联动角色每个效果前重新检查行动权限。
        self.state.apply_effect(
            self.owner,
            self.action,
            &Effect::ElementalToughness {
                amount,
                element,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target,
            },
        )
    }
    fn true_damage_highest_hp(&mut self, amount: f64) -> Result<(), String> {
        let i = self.owner;
        let targets = self.state.targets(i, self.action, Target::AllEnemies)?;
        let Some(victim) = targets.max_by(|&a, &b| {
            self.state.units[a.index()]
                .hp
                .total_cmp(&self.state.units[b.index()].hp)
                .then(b.cmp(&a))
        }) else {
            return Ok(());
        };
        let previous = self
            .state
            .damage_attack_type
            .replace(AttackType::TrueDamage);
        let result =
            self.state
                .resolve_hit(i.into(), victim, self.action, DamageResult::plain(amount));
        self.state.damage_attack_type = previous;
        result.map(|_| ())
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn weakness_override(&self, target: UnitId) -> Option<fn(f64) -> f64> {
        if self.units[target.index()].ally {
            return None;
        }
        self.listeners.performers.weakness
    }

    /// 控制与施放允许退场来源。未指定动作时使用登记的基础欢愉技。
    pub(in crate::engine) fn unit_event<E: UnitSignal + 'a>(
        &mut self,
        action: Option<crate::engine::EffectOrigin<'_>>,
        event: E,
        actor: Option<UnitId>,
    ) -> Result<(), String> {
        for i in 0..E::handlers(&self.listeners.performers).len() {
            let (owner, base, handler) = E::handlers(&self.listeners.performers)[i];
            let own = actor == Some(owner);
            let allowed = match E::AUDIENCE {
                Audience::Caster => own,
                Audience::Living => self.units[owner.index()].alive(),
                Audience::LivingOwner => own && self.units[owner.index()].alive(),
                Audience::All => true,
            };
            if !allowed {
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        self.unit_event(
            Some(action),
            Control {
                source_ally: self.units[source.index()].ally,
                target_ally: self.units[target.index()].ally,
            },
            None,
        )
    }

    pub(super) fn unit_attack(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        attack: SkillAttack,
    ) -> Result<(), String> {
        let skills = self
            .listeners
            .performers
            .special
            .get(&actor)
            .copied()
            .ok_or("missing performer attack owner")?;
        if !self.ensure_attack(actor, action)? {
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
            let Some((slot, next)) = resume(&self.performer_values(i))? else {
                continue;
            };
            if !self.can_act(i) {
                continue;
            }
            if self
                .field
                .side(false)
                .iter()
                .any(|&j| self.is_primary_enemy(i, j))
            {
                // 续放回合出队后若又发生清场，下一波可用原进度重新申请。
                if self.enqueue_if_new(
                    Pending {
                        actor: i,
                        kind: RequestKind::ExtraTurn,
                        summon: None,
                        action: None,
                        primary_target: None,
                        target_policy: state::TargetPolicy::ResumeTurn,
                    },
                    Some(InsertActionPriority::Chain),
                )? {
                    self.write_resource(i, i, slot, next)?;
                }
            }
        }
        Ok(())
    }
}
