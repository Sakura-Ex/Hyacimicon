//! 子效果临时使用的主目标、选人参数和伤害类别。返回时恢复外层输入。
use super::*;

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct DamageContext {
    pub(in crate::engine) element: Option<Element>,
    pub(in crate::engine) attack_type: Option<AttackType>,
}

impl DamageContext {
    pub(in crate::engine) fn new(element: Option<Element>, attack_type: AttackType) -> Self {
        Self {
            element,
            attack_type: Some(attack_type),
        }
    }
}

/// 目标和选人参数必须一起切换。周期事件只有持有者，独立反应从空目标开始。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct TargetContext {
    pub(in crate::engine) target: Option<UnitId>,
    pub(in crate::engine) frame: Option<TargetFrame>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 动作主目标独立于各段的临时选人，分段暂停时保留动作自身的绑定。
    pub(in crate::engine) fn with_bound_target<T>(
        &mut self,
        target: Option<UnitId>,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.bound_target, target);
        let result = run(self);
        self.bound_target = previous;
        result
    }

    pub(in crate::engine) fn with_target_context<T>(
        &mut self,
        context: TargetContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.target_context, context);
        let result = run(self);
        self.target_context = previous;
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

    pub(in crate::engine) fn with_damage_context<T>(
        &mut self,
        context: DamageContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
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
