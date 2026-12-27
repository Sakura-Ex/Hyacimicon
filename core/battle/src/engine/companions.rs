//! 只提供忆灵联动所需的战斗操作。联动状态随会话分支复制。
use super::*;
pub(super) use crate::model::links::Links;
use crate::model::links::{Battle, Event};
use crate::variables::ValueKey;
use resources::ResourceOrigin::{FixedEffect, RegularEffect};

impl<'a, F: DamageFormula> Battle for State<'a, F> {
    fn links(&self) -> &Links {
        &self.companions
    }
    fn links_mut(&mut self) -> &mut Links {
        &mut self.companions
    }
    fn alive(&self, i: UnitId) -> bool {
        self.units[i.index()].alive()
    }
    fn energy(&self, i: UnitId) -> (f64, f64) {
        let u = &self.units[i.index()];
        (u.energy, u.spec.max_energy)
    }
    fn max_hp(&self, i: UnitId) -> f64 {
        self.units[i.index()].health.max_hp
    }
    fn recharge(
        &mut self,
        actor: UnitId,
        to: UnitId,
        id: &str,
        amount: f64,
        fixed: bool,
    ) -> Result<(), String> {
        self.change_energy(
            actor,
            to,
            id.into(),
            amount,
            if fixed { FixedEffect } else { RegularEffect },
        )
    }
    fn apply(
        &mut self,
        actor: UnitId,
        id: &str,
        target: Option<UnitId>,
        effect: Effect,
    ) -> Result<(), String> {
        let saved = self.bound_target;
        if target.is_some() {
            self.bound_target = target;
        }
        let result = self.apply_effects(actor, id.into(), &[effect]);
        self.bound_target = saved;
        result
    }
    fn first(&mut self, actor: UnitId, id: &str, target: Target) -> Result<Option<UnitId>, String> {
        Ok(self.targets(actor, id.into(), target)?.next())
    }
    fn summon(&mut self, owner: UnitId, id: UnitId) -> Result<(), String> {
        self.summon_memosprite(owner, id)
    }
    fn advance(&mut self, i: UnitId) {
        if !self.accepts_advance(i) {
            return;
        }
        let axis = self.primary(i);
        if self.turn.map(state::NaturalTurn::axis) == Some(axis) {
            self.axes[axis].next_shift = DISTANCE;
        } else {
            self.axes[axis].remaining = 0.;
        }
    }
    fn invalidate_speed(&mut self, i: UnitId) {
        self.units[i.index()].modifiers.speed_dirty = true;
    }
    fn refresh(&mut self, actors: &[UnitId]) -> Result<(), String> {
        for &i in actors {
            self.prepare_speed(i, false)?;
        }
        self.sync_speeds()
    }
    fn timer(
        &mut self,
        owner: UnitId,
        key: &ValueKey,
        speed: f64,
        expiry: Effect,
    ) -> Result<(), String> {
        self.set_timer(owner, key, speed, DISTANCE / speed, Some(expiry))
    }
    fn cancel(&mut self, owner: UnitId, key: &ValueKey) {
        self.cancel_timer_action(owner, key);
    }
    fn current_source(&self, actor: UnitId) -> Option<UnitId> {
        let source = self.memosprite_owner(actor)?;
        (self.owned_memosprite(source) == Some(actor)).then_some(source)
    }
    fn form(&self, owner: UnitId) -> Option<&UltimateForm> {
        self.input
            .mechanics
            .resource_forms
            .get(&self.units[owner.index()].spec.rule_id)
    }
    fn value(&self, i: UnitId, key: &ValueKey) -> Option<f64> {
        self.units[i.index()].dynamic_values.get(key).copied()
    }
    fn clear(&mut self, i: UnitId, key: &ValueKey) -> Result<(), String> {
        self.clear_dynamic_value(i, key)
    }
    /// 伙伴声明通过名称查询。引擎已有 `ModifierId` 时直接按编号检查实例，保留来源和链接筛选。
    fn applied(&self, actor: UnitId, to: UnitId, name: &str) -> bool {
        self.modifier_index.resolve(name).is_some_and(|key| {
            self.units[to.index()]
                .modifiers
                .instances
                .iter()
                .any(|m| m.link.is_none() && m.state.source == actor && m.state.id == key)
        })
    }
    fn true_hit(
        &mut self,
        actor: UnitId,
        target: UnitId,
        action: &str,
        amount: f64,
    ) -> Result<(), String> {
        let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
        let result = self.resolve_hit(
            actor.into(),
            target,
            action.into(),
            DamageResult::plain(amount),
        );
        self.damage_attack_type = saved;
        result.map(|_| ())
    }
    fn attacked(&self) -> &[UnitId] {
        &self.attack.targets
    }
    fn target(&self) -> Option<UnitId> {
        self.bound_target
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn companion_snapshot(&self, units: &mut [UnitResult]) {
        if self.companions.is_empty() {
            return;
        }
        for (visible, out) in units.iter_mut().enumerate() {
            self.companions.project(
                self.runtime_actor_index(visible),
                |owner| self.units[owner.index()].alive(),
                out,
            );
        }
    }
    pub(super) fn linked_event(&mut self, actor: UnitId, event: LinkSignal) -> Result<(), String> {
        Links::dispatch(self, Event::Signal(actor, event))
    }
    pub(super) fn companion_target(&self, actor: UnitId, action: &Action) -> Option<UnitId> {
        self.companions
            .preferred(actor, &action.id)
            .filter(|&i| self.is_primary_enemy(actor, i))
    }
    pub(super) fn companion_auto(&self, actor: UnitId, action: &Action) -> bool {
        self.companions.auto(actor, &action.id, |i| {
            let u = &self.units[i.index()];
            (u.hp, u.health.max_hp)
        })
    }
    pub(super) fn character_sprite_enter(&mut self, owner: UnitId, actor: UnitId) {
        Links::enter(self, owner, actor);
    }
    pub(super) fn character_sprite_exit(&mut self, actor: UnitId) -> Result<(), String> {
        Links::dispatch(self, Event::Exit(actor))
    }
    pub(super) fn companion_immune(&self, actor: UnitId, kind: StatusKind) -> bool {
        self.companions.immune(actor, kind)
    }
    pub(super) fn companion_cast(&mut self, actor: UnitId, a: &Action) -> Result<(), String> {
        Links::dispatch(self, Event::Cast(actor, a))
    }
    pub(super) fn companion_attribute(&self, i: UnitId, stat: Attribute) -> f64 {
        self.companions.attribute(
            i,
            stat,
            |owner| self.units[owner.index()].alive(),
            |owner| {
                let u = &self.units[owner.index()];
                self.input
                    .mechanics
                    .base_speed
                    .get(&u.spec.rule_id)
                    .copied()
                    .unwrap_or(u.spec.stats.speed)
            },
            |actor| self.axes[self.primary(actor)].speed,
        )
    }
    pub(super) fn character_attack_start(&mut self, actor: UnitId, action: &str) {
        if self.event_depth == 0 {
            self.companions
                .attack_start(actor, action, self.bound_target);
        }
    }
    pub(super) fn character_attack_group_end(
        &mut self,
        actor: UnitId,
        action: &str,
    ) -> Result<(), String> {
        if self.event_depth != 0 {
            return Ok(());
        }
        Links::dispatch(self, Event::GroupEnd(actor, action))
    }
    pub(super) fn character_before_hit(
        &self,
        actor: UnitId,
        action: &str,
        bonus: &mut f64,
    ) -> Option<usize> {
        self.companions.before_hit(
            actor,
            action,
            || self.axes[self.primary(actor)].speed,
            bonus,
        )
    }
    pub(super) fn character_record_hit(&mut self, index: usize, target: UnitId, amount: f64) {
        self.companions.record(index, target, amount);
    }
    pub(super) fn companion_end(
        &mut self,
        actor: UnitId,
        a: &Action,
        unit: bool,
    ) -> Result<(), String> {
        Links::dispatch(self, Event::End(actor, a, unit))
    }
}
