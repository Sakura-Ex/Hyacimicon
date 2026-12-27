//! 将光阴织成黄金。
use crate::light_cones::support::*;

// 织锦由主人保存层数。重召时把现有层数复制给新实例，满层加成只登记一次。

/// @cone 23036
pub(in crate::light_cones) fn share_brocade(
    [_, stack_limit, basic_per_stack, crit_per_stack]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let shared = move |register: &mut Register<'_>, grow: bool| -> Steps {
        let owner = layers(
            register,
            "weave",
            stack_limit,
            None,
            separate(vec![bonus(Attribute::CritDamage, crit_per_stack)]),
        )?;
        let sprite = register(
            "woven",
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: stack_limit,
                lifetime: None,
                properties: separate(vec![bonus(Attribute::CritDamage, crit_per_stack)]),
            },
            None,
        )?;
        let full = define(
            register,
            "gold",
            None,
            separate(vec![attacks(
                true,
                false,
                false,
                false,
                basic_per_stack * f64::from(stack_limit),
            )]),
        )?;
        let count = stacks(&owner, SelfUnit);
        let mut effects = vec![];
        if grow {
            effects.push(activate(owner, SelfUnit))
        }
        effects.push(when(
            compare(count.clone(), Comparison::Greater, num(0.)),
            vec![add_stacks(sprite, OwnedMemosprite, count.clone())],
        ));
        effects.push(when(
            compare(count, Comparison::GreaterEqual, num(f64::from(stack_limit))),
            both(full),
        ));
        Ok(effects)
    };
    Some(vec![
        ConeEffect {
            condition: Some(our_pair(EventSource)),
            ..watch(E::AttackCompleted, move |register| shared(register, true))
        },
        sprite_event(E::MemospriteEnter, move |register| shared(register, false)),
    ])
}
