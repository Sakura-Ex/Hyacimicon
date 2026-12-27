use super::*;
// 进退场的来源是主人。施放、回合与攻击事件的实际来源是当前在场的忆灵。
pub(in crate::light_cones) fn sprite_source() -> Condition {
    Condition::OwnedSprite {
        target: EventSource,
    }
}
pub(in crate::light_cones) fn our_pair(target: Target) -> Condition {
    any(vec![
        Condition::SameUnit {
            left: SelfUnit,
            right: target,
        },
        Condition::OwnedSprite { target },
    ])
}
pub(in crate::light_cones) fn sprite_event(
    event: E,
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    let condition = match event {
        E::MemospriteEnter | E::MemospriteExit => flag(EventFlag::SourceIsSelf),
        _ => sprite_source(),
    };
    ConeEffect {
        condition: Some(condition),
        ..watch(event, build)
    }
}
pub(in crate::light_cones) fn separate(mut changes: Vec<PropertyChange>) -> Vec<PropertyChange> {
    changes.push(constant(P::ExcludeFromInheritance, 1.));
    changes
}
pub(in crate::light_cones) fn both(id: String) -> Vec<Effect> {
    vec![
        activate(id.clone(), SelfUnit),
        activate(id, OwnedMemosprite),
    ]
}
pub(in crate::light_cones) fn pair_buff(
    reg: &mut Register<'_>,
    name: &str,
    n: u32,
    changes: Vec<PropertyChange>,
) -> Steps {
    Ok(both(define(reg, name, turns(n), separate(changes))?))
}
