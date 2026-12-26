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
    fn alive(&self, i: usize) -> bool {
        self.units[i].alive()
    }
    fn energy(&self, i: usize) -> (f64, f64) {
        let u = &self.units[i];
        (u.energy, u.spec.max_energy)
    }
    fn max_hp(&self, i: usize) -> f64 {
        self.units[i].health.max_hp
    }
    fn recharge(
        &mut self,
        actor: usize,
        to: usize,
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
        actor: usize,
        id: &str,
        target: Option<usize>,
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
    fn first(&mut self, actor: usize, id: &str, target: Target) -> Result<Option<usize>, String> {
        Ok(self.targets(actor, id.into(), target)?.next())
    }
    fn summon(&mut self, owner: usize, id: &str) -> Result<(), String> {
        self.summon_memosprite(owner, id)
    }
    fn advance(&mut self, i: usize) {
        let axis = self.primary(i);
        if self.turn.map(state::NaturalTurn::axis) == Some(axis) {
            self.axes[axis].next_shift = DISTANCE;
        } else {
            self.axes[axis].remaining = 0.;
        }
    }
    fn invalidate_speed(&mut self, i: usize) {
        self.units[i].modifiers.speed_dirty = true;
    }
    fn refresh(&mut self, actors: &[usize]) -> Result<(), String> {
        for &i in actors {
            self.prepare_speed(i, false)?;
        }
        self.sync_speeds()
    }
    fn timer(
        &mut self,
        owner: usize,
        key: &ValueKey,
        speed: f64,
        expiry: Effect,
    ) -> Result<(), String> {
        self.set_timer(owner, key, speed, DISTANCE / speed, Some(expiry))
    }
    fn cancel(&mut self, owner: usize, key: &ValueKey) {
        self.cancel_timer_action(owner, key);
    }
    fn current_source(&self, actor: usize) -> Option<usize> {
        let source = self.memosprite_owner(actor)?;
        (self.owned_memosprite(source) == Some(actor)).then_some(source)
    }
    fn form(&self, owner: usize) -> Option<&UltimateForm> {
        self.input
            .mechanics
            .resource_forms
            .get(self.units[owner].spec.id)
    }
    fn value(&self, i: usize, key: &ValueKey) -> Option<f64> {
        self.units[i].dynamic_values.get(key).copied()
    }
    fn clear(&mut self, i: usize, key: &ValueKey) -> Result<(), String> {
        self.clear_dynamic_value(i, key)
    }
    fn applied(&self, actor: usize, to: usize, name: &str) -> bool {
        self.modifier_index.resolve(name).is_some_and(|key| {
            self.units[to]
                .modifiers
                .instances
                .iter()
                .any(|m| m.link.is_none() && m.source_index == actor && m.state.id == key)
        })
    }
    fn true_hit(
        &mut self,
        actor: usize,
        target: usize,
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
        result
    }
    fn attacked(&self) -> &[usize] {
        &self.attack.targets
    }
    fn target(&self) -> Option<usize> {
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
                |owner| self.units[owner].alive(),
                out,
            );
        }
    }
    pub(super) fn linked_event(&mut self, actor: usize, event: LinkSignal) -> Result<(), String> {
        Links::dispatch(self, Event::Signal(actor, event))
    }
    pub(super) fn companion_target(&self, actor: usize, action: &Action) -> Option<usize> {
        self.companions
            .preferred(actor, &action.id)
            .filter(|&i| self.is_primary_enemy(actor, i))
    }
    pub(super) fn companion_auto(&self, actor: usize, action: &Action) -> bool {
        self.companions.auto(actor, &action.id, |i| {
            let u = &self.units[i];
            (u.hp, u.health.max_hp)
        })
    }
    pub(super) fn character_sprite_enter(&mut self, owner: usize, actor: usize) {
        Links::enter(self, owner, actor);
    }
    pub(super) fn character_sprite_exit(&mut self, actor: usize) -> Result<(), String> {
        Links::dispatch(self, Event::Exit(actor))
    }
    pub(super) fn companion_immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.companions.immune(actor, kind)
    }
    pub(super) fn companion_cast(&mut self, actor: usize, a: &Action) -> Result<(), String> {
        Links::dispatch(self, Event::Cast(actor, a))
    }
    pub(super) fn companion_attribute(&self, i: usize, stat: Attribute) -> f64 {
        self.companions.attribute(
            i,
            stat,
            |owner| self.units[owner].alive(),
            |owner| {
                let u = &self.units[owner];
                self.input
                    .mechanics
                    .base_speed
                    .get(u.spec.id)
                    .copied()
                    .unwrap_or(u.spec.stats.speed)
            },
            |actor| self.axes[self.primary(actor)].speed,
        )
    }
    pub(super) fn character_attack_start(&mut self, actor: usize, action: &str) {
        if self.event_depth == 0 {
            self.companions
                .attack_start(actor, action, self.bound_target);
        }
    }
    pub(super) fn character_attack_group_end(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        if self.event_depth != 0 {
            return Ok(());
        }
        Links::dispatch(self, Event::GroupEnd(actor, action))
    }
    pub(super) fn character_before_hit(
        &self,
        actor: usize,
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
    pub(super) fn character_record_hit(&mut self, index: usize, target: usize, amount: f64) {
        self.companions.record(index, target, amount);
    }
    pub(super) fn companion_end(
        &mut self,
        actor: usize,
        a: &Action,
        unit: bool,
    ) -> Result<(), String> {
        Links::dispatch(self, Event::End(actor, a, unit))
    }
}
