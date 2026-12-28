use super::*;
// 追击以外的附加伤害沿用原本的命中名单，不能再次派发普通命中。
pub(in crate::light_cones) fn random_hit(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            count: Some(1),
            ..struck()
        },
        effects,
    }
}
pub(in crate::light_cones) fn extra(
    source: Target,
    ratio: f64,
    flat: Expression,
    target: Target,
) -> Effect {
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: num(ratio),
        flat,
        element: DamageElement::Unit { target: source },
        attack_type: AttackType::Pursued,
        can_crit: true,
        target,
        counts_as_hit: false,
    }
}
pub(in crate::light_cones) fn basic_skill() -> Condition {
    any(vec![cast(Act::Basic), cast(Act::Skill)])
}
pub(in crate::light_cones) fn direct() -> Condition {
    all(vec![
        hostile(),
        not(flag(EventFlag::SharedDamage)),
        not(flag(EventFlag::AdditionalDamage)),
        not(flag(EventFlag::BreakDamage)),
        not(hit(AttackType::Dot)),
    ])
}

// 击破以受击者为事件主体。只有击破来源是装备者时才触发。
pub(in crate::light_cones) fn on_break(
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    ConeEffect {
        condition: Some(flag(EventFlag::SourceIsSelf)),
        ..watch(E::Break, build)
    }
}

pub(in crate::light_cones) fn next_ally(amount: f64, n: u32) -> ConeEffect {
    on(E::ActionEnd, move |reg| {
        let id = define(
            reg,
            "relay",
            turns(n),
            vec![constant(P::DamageBonus, amount)],
        )?;
        let selection = TargetSelection {
            order: TargetOrder::NextAction,
            count: Some(1),
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        };
        Ok(vec![when(
            cast(Act::Skill),
            vec![Effect::WithTargets {
                selection,
                effects: vec![activate(id, ContextTarget)],
            }],
        )])
    })
}
pub(in crate::light_cones) fn skill_or_ultimate() -> Condition {
    any(vec![cast(Act::Skill), cast(Act::Ultimate)])
}

pub(in crate::light_cones) fn points(amount: f64) -> Effect {
    Effect::GainPunchlines { amount }
}
