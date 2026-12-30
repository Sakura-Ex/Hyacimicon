//! 只提供忆灵联动所需的战斗操作。联动状态随会话分支复制。
use super::*;
use crate::model::links::Battle;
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
        self.units[i].alive()
    }
    fn energy(&self, i: UnitId) -> (f64, f64) {
        let u = &self.units[i];
        (u.energy, u.spec.max_energy)
    }
    fn max_hp(&self, i: UnitId) -> f64 {
        self.units[i].health.max_hp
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
        self.with_bound_target(target.or(self.bound_target), |state| {
            state.apply_effects(actor, id.into(), &[effect])
        })
    }
    fn first(&mut self, actor: UnitId, id: &str, target: Target) -> Result<Option<UnitId>, String> {
        Ok(self.targets(actor, id.into(), target)?.next())
    }
    fn summon(&mut self, owner: UnitId, id: UnitId) -> Result<(), String> {
        self.summon_memosprite(owner, id, None)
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
        self.units[i].modifiers.speed_dirty = true;
    }
    fn refresh(&mut self, actors: &[UnitId]) -> Result<(), String> {
        for &i in actors {
            self.prepare_speed(i, false)?;
        }
        self.settle_live_panel()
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
        self.rules().resource_forms.get(&self.rule_id(owner))
    }
    fn value(&self, i: UnitId, key: &ValueKey) -> Option<f64> {
        self.units[i].dynamic_values.get(key).copied()
    }
    fn clear(&mut self, i: UnitId, key: &ValueKey) -> Result<(), String> {
        self.clear_dynamic_value(i, key)
    }
    /// 伙伴声明通过名称查询。引擎已有 `ModifierId` 时直接按编号检查实例，保留来源和链接筛选。
    fn applied(&self, actor: UnitId, to: UnitId, name: &str) -> bool {
        self.modifier_index.resolve(name).is_some_and(|key| {
            self.units[to]
                .modifiers
                .instances_from(Some(actor))
                .any(|m| m.link.is_none() && m.state.id == key)
        })
    }
    fn true_hit(
        &mut self,
        actor: UnitId,
        target: UnitId,
        action: &str,
        amount: f64,
    ) -> Result<(), String> {
        self.resolve_true_damage(actor.into(), target, action.into(), amount)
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
                |owner| self.units[owner].alive(),
                out,
            );
        }
    }
    pub(super) fn companion_target(&self, actor: UnitId, action: &Action) -> Option<UnitId> {
        self.companions
            .preferred(actor, &action.id)
            .filter(|&i| self.is_primary_enemy(actor, i))
    }
    pub(super) fn companion_auto(&self, actor: UnitId, action: &Action) -> bool {
        self.companions.auto(actor, &action.id, |i| {
            let u = &self.units[i];
            (u.hp, u.health.max_hp)
        })
    }
}
