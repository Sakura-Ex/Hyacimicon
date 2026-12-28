//! 角色监听器及其挂载的父修饰器。
use crate::content::prelude::*;
/// 登记此回调的父修饰器。
pub(super) const REFUND_ENERGY_PARENT: ModifierKey = super::generated_keys::ENERGY_REFUND;
/// 在角色解锁条件满足后调用，将返回值按配置顺序挂到 `REFUND_ENERGY_PARENT` 对应的修饰器。各参数为组装时确定的非负有限能量值，单位为点。
pub(super) fn refund_energy(refund: f64) -> ModifierTrigger {
    ModifierTrigger {
        event: BattleEvent::BeforeSkillUse,
        effects: vec![crate::content::characters::support::when(
            Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            vec![
                Effect::Energy {
                    amount: refund,
                    target: Target::SelfUnit,
                },
                Effect::RemoveModifier {
                    id: REFUND_ENERGY_PARENT.into(),
                    from_any_source: false,
                    target: Target::EventSource,
                },
            ],
        )],
    }
}
