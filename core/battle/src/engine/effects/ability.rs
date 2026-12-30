//! 显式挂载、调用和解除单位持有的能力。生命周期任务共用普通效果执行器。
use super::{ExecutionActor, Response};
use crate::dynamic_scope::DynamicScope;
use crate::engine::*;
use crate::expression::Expression;
use crate::variables::VariableId;

// 按名调用可形成环。Windows 调试构建在通用的 64 层效果上限前就可能耗尽线程栈。
// 单独限制同时执行的能力任务，允许带退出条件的重挂和跨能力调用。
const MAX_ABILITY_DEPTH: u8 = 16;

impl<'a, F: DamageFormula> State<'a, F> {
    fn ability_lifecycle(&self, id: &str) -> Result<(EventNameId, &'a AbilityLifecycle), String> {
        self.listeners
            .names
            .ability(id)
            .ok_or_else(|| format!("unknown ability lifecycle {id}"))
    }

    pub(super) fn attach_ability(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        id: &str,
        variables: &[(VariableId, Expression)],
    ) -> Result<(), String> {
        let (key, rule) = self.ability_lifecycle(id)?;
        let owner = self
            .effect_values(actor, action)
            .expression_target(actor, target)?;
        if self.attached_abilities.contains_key(&(owner, key)) {
            return Ok(());
        }
        let mut parameters: Vec<(VariableId, f64)> = Vec::with_capacity(variables.len());
        for (slot, value) in variables {
            if parameters
                .iter()
                .any(|(other, _)| other.index() == slot.index())
            {
                return Err(format!("duplicate ability slot {} for {id}", slot.index()));
            }
            parameters.push((*slot, self.effect_value(actor, action, value)?));
        }
        // 初始化中允许立即撤销自身。任务返回时不再写入，避免复活已解除的能力。
        self.attached_abilities.insert((owner, key), parameters);
        trace!(self, "ability_added", actor, owner, id);
        self.with_ability_response(owner, |state| {
            state.apply_attached_ability(owner, action, id, &rule.on_add)
        })
    }

    pub(super) fn detach_ability(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        id: &str,
    ) -> Result<(), String> {
        let (key, rule) = self.ability_lifecycle(id)?;
        let owner = self
            .effect_values(actor, action)
            .expression_target(actor, target)?;
        // 清理使用旧参数。回调可以用新参数重新挂载同名能力。
        let Some(parameters) = self.attached_abilities.remove(&(owner, key)) else {
            return Ok(());
        };
        trace!(self, "ability_removed", actor, owner, id);
        self.with_ability_response(owner, |state| {
            state.ability_tasks(owner, action, id, &parameters, &rule.on_remove)
        })
    }

    /// 挂载和解除以持有者的单位身份独立响应。显式调用继续使用调用方的目标帧。
    fn with_ability_response(
        &mut self,
        owner: UnitId,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let executor = ExecutionActor::unit(self.unit_life(owner));
        self.with_response(
            Response::immediate(executor),
            self.capture_response_targets(),
            run,
        )
    }

    pub(super) fn apply_attached_ability(
        &mut self,
        owner: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        effects: &[Effect],
    ) -> Result<(), String> {
        let Some(key) = self.listeners.names.lookup(id) else {
            return Ok(());
        };
        let Some(parameters) = self.attached_abilities.get(&(owner, key)).cloned() else {
            return Ok(());
        };
        self.ability_tasks(owner, action, id, &parameters, effects)
    }

    fn ability_tasks(
        &mut self,
        owner: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        parameters: &[(VariableId, f64)],
        effects: &[Effect],
    ) -> Result<(), String> {
        if effects.is_empty() {
            return Ok(());
        }
        if self.ability_depth >= MAX_ABILITY_DEPTH {
            return Err(format!(
                "ability task nesting exceeds {MAX_ABILITY_DEPTH} for {id} on {owner}"
            ));
        }
        self.ability_depth += 1;
        let result = self.with_source_scope(super::SourceScope::Unit(None), |state| {
            state.apply_scoped_effects(owner, action, DynamicScope::Ability, parameters, effects)
        });
        self.ability_depth -= 1;
        result
    }
}
