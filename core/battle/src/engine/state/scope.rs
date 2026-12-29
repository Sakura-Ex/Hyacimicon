//! 子效果临时使用的主目标、选人参数和伤害类别。返回时恢复外层输入。
use super::*;

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct DamageContext {
    pub(in crate::engine) element: Option<Element>,
    pub(in crate::engine) attack_type: Option<AttackType>,
    pub(in crate::engine) tag: Option<u32>,
    aliases: AliasScope,
}

/// 监听器仍能读取正在结算的攻击，另起攻击时才隔离进入监听前的别名。
#[derive(Clone, Copy, Default)]
struct AliasScope {
    depth: u32,
    listener_start: usize,
    attack_start: usize,
}

impl DamageContext {
    pub(in crate::engine) fn new(element: Option<Element>, attack_type: AttackType) -> Self {
        Self {
            element,
            attack_type: Some(attack_type),
            ..Default::default()
        }
    }

    pub(in crate::engine) fn begin_attack(&mut self) {
        self.aliases.attack_start = self.aliases.listener_start;
    }

    pub(super) fn alias_start(&self) -> usize {
        self.aliases.attack_start
    }
}

/// 目标和选人参数必须一起切换。周期事件只有持有者，独立反应从空目标开始。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct TargetContext {
    pub(in crate::engine) target: Option<UnitId>,
    pub(in crate::engine) frame: Option<TargetFrame>,
}

impl TargetContext {
    pub(in crate::engine) fn resolve_opening(&mut self, opening: ControlledOpening) {
        if let Some(frame) = &mut self.frame {
            opening.resolve(frame);
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 准备、插入与独立反应临时绑定指定目标，返回时恢复外层动作。
    pub(in crate::engine) fn with_bound_target<T>(
        &mut self,
        target: Option<UnitId>,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.bound_target, target);
        let opening = std::mem::replace(&mut self.controlled_opening, ControlledOpening::Closed);
        let result = self.with_target_context(self.target_context, run);
        self.controlled_opening = opening;
        self.bound_target = previous;
        result
    }

    /// 每条响应都能读取入口的主目标与选人序号。响应自己选敌时，后续监听器仍从入口开始。
    pub(in crate::engine) fn with_callback_targets<T>(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.in_target_response, true);
        let result = self.with_bound_target(self.bound_target, run);
        self.in_target_response = previous;
        result
    }

    pub(in crate::engine) fn with_target_context<T>(
        &mut self,
        context: TargetContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.target_context, context);
        let primary = self.bound_target;
        let opening = self.controlled_opening;
        self.target_context.resolve_opening(opening);
        let result = run(self);
        self.target_context = previous;
        // 子选区的显式重选留在本次入选内。受控首读属于整段，即使随后局部重选也沿用首读结果。
        match self.controlled_opening {
            ControlledOpening::Resolved { primary, .. } if opening.pending() && result.is_ok() => {
                self.bound_target = primary;
                self.target_context.resolve_opening(self.controlled_opening);
            }
            _ => {
                self.bound_target = primary;
                self.controlled_opening = opening;
            }
        }
        result
    }

    pub(in crate::engine) fn with_target_scope<T>(
        &mut self,
        target: UnitId,
        frame: TargetFrame,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_target_context(
            TargetContext {
                target: Some(target),
                frame: Some(frame),
            },
            run,
        )
    }

    /// 同一事件内嵌套的效果列表共用入口，保留监听器自己声明的别名。
    pub(in crate::engine) fn with_listener_aliases<T>(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let outer = self.damage_context.aliases;
        if outer.depth == self.event_depth {
            return run(self);
        }
        self.damage_context.aliases.depth = self.event_depth;
        self.damage_context.aliases.listener_start = self.attack_type_aliases.len();
        let result = run(self);
        self.damage_context.aliases = outer;
        result
    }

    pub(in crate::engine) fn with_damage_context<T>(
        &mut self,
        mut context: DamageContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        // 切换元素和类别时沿用当前效果声明的标记和别名范围。
        context.tag = self.damage_context.tag;
        context.aliases = self.damage_context.aliases;
        let previous = std::mem::replace(&mut self.damage_context, context);
        let result = run(self);
        self.damage_context = previous;
        result
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn failed_child_restores_binding_target_indices_and_damage() {
        let scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let mut battle = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let first = UnitId(0);
        let other = UnitId(1);
        battle.bound_target = Some(other);
        battle.target_context = TargetContext {
            target: Some(first),
            frame: Some(battle.target_scope(Some(other), 2)),
        };
        battle.damage_context = DamageContext::new(Some(Element::Ice), AttackType::Insert);
        let failed = battle.with_bound_target(Some(first), |state| {
            state.with_target_scope(other, state.target_scope(Some(first), 1), |state| {
                state.with_damage_context(Default::default(), |state| {
                    assert_eq!(state.bound_target, Some(first));
                    assert_eq!(state.target_context.target, Some(other));
                    assert_eq!(state.target_context.frame.unwrap().target_index, 1);
                    assert_eq!(state.damage_context.attack_type, None);
                    Err::<(), _>("nested effect failed".into())
                })
            })
        });
        assert_eq!(failed.unwrap_err(), "nested effect failed");
        assert_eq!(battle.bound_target, Some(other));
        assert_eq!(battle.target_context.target, Some(first));
        let frame = battle.target_context.frame.unwrap();
        assert_eq!(frame.primary, Some(other));
        assert_eq!(frame.target_index, 2);
        assert_eq!(battle.damage_context.element, Some(Element::Ice));
        assert_eq!(battle.damage_context.attack_type, Some(AttackType::Insert));
    }
}
