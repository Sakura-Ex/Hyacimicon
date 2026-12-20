use super::*;

fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: Expr,
    amount: f64,
) -> Vec<Effect> {
    let mut out = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage {
        out.push(Effect::ElementalToughness {
            amount,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    out
}

fn blast(b: &CharacterBuild, main: f64, side: f64, weight: f64, stance: f64) -> Vec<Effect> {
    let mut out = hit(
        b,
        AbilityTarget,
        AttackType::Direct,
        n(main * weight),
        stance * weight,
    );
    out.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(
            b,
            ContextTarget,
            AttackType::Direct,
            n(side * weight),
            (stance - 10.) * weight,
        ),
    });
    out
}

// 弹射击杀可能改变存活人数。均分段在出手前重新取一次名单。
fn split(b: &CharacterBuild, kind: AttackType, ratio: Expr) -> Vec<Effect> {
    let mut out = count_enemies();
    let ratio = Expr::Divide {
        left: ratio.into(),
        right: var(ENEMIES).into(),
    };
    out.push(when(
        at_least(ENEMIES, 1.),
        hit(b, Target::AllEnemies, kind, ratio, 20.),
    ));
    out
}

fn rain(b: &CharacterBuild, skill: f64) -> Action {
    let spent = Expr::Minimum {
        left: var(SCOURGE).into(),
        right: n(4.).into(),
    };
    let mut out = vec![
        set(SPENT, spent),
        set(
            SCOURGE,
            Expr::Subtract {
                left: var(SCOURGE).into(),
                right: var(SPENT).into(),
            },
        ),
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: SelfUnit,
        },
        set(TOTAL, n(0.)),
        Effect::DynamicBounce {
            hits: mul(n(4.), var(SPENT)),
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: hit(
                b,
                ContextTarget,
                AttackType::Direct,
                n(0.225 * skill),
                10. / 3.,
            ),
        },
        when(
            at_least(SPENT, 4.),
            split(b, AttackType::Direct, n(2.25 * skill)),
        ),
        Effect::AttackFinish,
    ];
    if b.eidolons >= 6 {
        // Rank06 的 AllEnemy.GetAliveOnly.SortByHP.SelectLast 读取天裁结束后的当前生命。
        out.push(Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::HighestHp,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::TrueDamage {
                amount: mul(var(TOTAL), n(0.36)),
                target: ContextTarget,
            }],
        });
    }
    if b.eidolons >= 2 {
        out.push(when(
            at_least(SPENT, 4.),
            vec![Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: SelfUnit,
            }],
        ));
    }
    action(RAIN, ActionKind::Skill, out)
}

fn counter(b: &CharacterBuild, skill: f64) -> Action {
    let scale = add(n(1.), mul(n(0.2), var(STACKS)));
    let mut out = hit(
        b,
        Target::AllEnemies,
        AttackType::Insert,
        mul(n(0.2 * skill), scale.clone()),
        10.,
    );
    out.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(
            b,
            ContextTarget,
            AttackType::Insert,
            mul(n(0.15 * skill), scale),
            5.,
        ),
    });
    let effects = vec![
        Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Direct,
            effects: out,
        },
        Effect::AttackFinish,
        remove(GUARD),
        set(STACKS, n(0.)),
    ];
    action(COUNTER, ActionKind::FollowUp, effects)
}

pub(super) fn build(b: &CharacterBuild) -> Vec<Action> {
    let basic = 0.4 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3));
    let skill = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
    let ultimate = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    let mut normal = hit(b, AbilityTarget, AttackType::Direct, n(basic), 10.);
    normal.push(Effect::AttackFinish);
    let mut strike = vec![flame(2.)];
    strike.extend(blast(b, 1.5 * skill, 0.6 * skill, 1., 20.));
    strike.push(Effect::AttackFinish);
    let mut enter = vec![gain(n(4.)), apply(FORM)];
    if b.eidolons >= 1 {
        enter.push(apply(E1));
    }
    enter.extend(count_enemies());
    let mut enhanced = vec![gain(n(2.))];
    for weight in [0.3, 0.7] {
        enhanced.extend(blast(b, 2.5 * basic, 0.75 * basic, weight, 30.));
    }
    enhanced.push(Effect::AttackFinish);
    let mut guard = count_enemies();
    guard.extend([
        gain(var(ENEMIES)),
        set(STACKS, n(if b.eidolons >= 4 { 5. } else { 1. })),
        apply(GUARD),
        Effect::Advance {
            fraction: 1.,
            target: Target::AllEnemies,
        },
    ]);
    let ratio = mul(
        n(4.8 * ultimate),
        add(n(1.), mul(n(-0.125), var(REMAINING))),
    );
    let mut last = split(b, AttackType::Ultimate, ratio);
    last.push(Effect::AttackFinish);
    let mut actions = vec![
        Action {
            sp_cost: 1,
            ..action("phainon.skill", ActionKind::Skill, strike)
        },
        Action {
            sp_gain: 1,
            ..action("phainon.basic", ActionKind::Basic, normal)
        },
        action("phainon.ultimate", ActionKind::Ultimate, enter),
        action(BASIC, ActionKind::Basic, enhanced),
        action(GUARD, ActionKind::Skill, guard),
        rain(b, skill),
        counter(b, skill),
        action(FINISHER, ActionKind::FollowUp, last),
    ];
    if b.technique {
        let mut opening = hit(b, Target::AllEnemies, AttackType::Maze, n(2.), 20.);
        opening.push(Effect::AttackFinish);
        actions.push(action(TECHNIQUE, ActionKind::FollowUp, opening));
    }
    actions
}
