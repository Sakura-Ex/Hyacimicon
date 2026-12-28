//! 各命途角色共用的状态与条件效果。

use crate::{
    content::characters::n,
    content::prelude::{Condition, Effect, ModifierKey, Target},
    modifiers::{Property, PropertyChange},
};

/// 对指定对象施加一层状态。
pub(crate) fn grant(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 判断指定对象中是否有人持有该状态。
pub(crate) fn has(key: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: key.into(),
        target,
    }
}

/// 条件成立时依次执行本组效果。
pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

/// 声明状态每层贡献的固定属性值。
pub(crate) fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 撤销当前施加者施加的全部同名状态，包括暂时离场的持有者。
pub(crate) fn revoke(key: ModifierKey) -> Effect {
    Effect::RevokeModifier { id: key.into() }
}
