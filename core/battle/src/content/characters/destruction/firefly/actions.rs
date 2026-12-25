//! 强化战技逐段结算主目标与邻位，共享同一个攻击实例。
use super::*;

fn splash(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

/// 每波先植入火弱点，再对全体造成秘技伤害。
pub(super) fn technique(b: &CharacterBuild) -> Action {
    let mut effects = vec![grant(FIRE_WEAKNESS, Target::AllEnemies)];
    effects.extend(attack_hit(
        Element::Fire,
        Target::AllEnemies,
        AttackType::Maze,
        n(2.),
        20.,
        b.break_damage,
    ));
    effects.push(Effect::AttackFinish);
    Action {
        id: TECHNIQUE.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

fn levels(b: &CharacterBuild) -> (f64, f64) {
    let bonus = u8::from(b.eidolons >= 3);
    (
        0.4 + 0.1 * f64::from(b.levels.basic + bonus),
        growth(b.levels.skill + 2 * bonus),
    )
}

/// 普通战技先耗血，固定回能，提前量留到自然回合重排时兑现。
pub(super) fn normal(b: &CharacterBuild) -> [Action; 2] {
    let (basic, skill) = levels(b);
    let mut effects = vec![
        Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.4 },
            minimum_hp: 1.,
            target: SelfUnit,
        },
        Effect::Energy {
            amount: 240. * (0.5 + 0.01 * skill),
            target: SelfUnit,
        },
    ];
    for share in [0.4, 0.6] {
        effects.extend(attack_hit(
            Element::Fire,
            AbilityTarget,
            AttackType::Direct,
            n((1. + 0.1 * skill) * share),
            20. * share,
            b.break_damage,
        ));
    }
    effects.extend([
        Effect::AttackFinish,
        Effect::AdvanceNext {
            fraction: 0.25,
            target: SelfUnit,
        },
    ]);
    let skill = Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    };
    let mut effects = attack_hit(
        Element::Fire,
        AbilityTarget,
        AttackType::Direct,
        n(basic),
        10.,
        b.break_damage,
    );
    effects.push(Effect::AttackFinish);
    [
        skill,
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects,
        },
    ]
}

/// 行迹用两层和三层分别表示 100% 和 150% 转化倍率。
fn super_break(b: &CharacterBuild) -> Effect {
    let effect = break_effect(b);
    let stacks = |value| Effect::AddModifier {
        id: SUPER.into(),
        target: SelfUnit,
        stacks: n(value),
    };
    Effect::Conditional {
        condition: compare(effect.clone(), Comparison::GreaterEqual, 3.),
        then_effects: vec![stacks(3.)],
        else_effects: vec![when(
            compare(effect, Comparison::GreaterEqual, 1.5),
            vec![stacks(2.)],
        )],
    }
}

fn hit(
    b: &CharacterBuild,
    rules: Option<&Rules>,
    target: Target,
    ratio: Expr,
    stance: f64,
    share: f64,
) -> Vec<Effect> {
    let mut effects = vec![attack_damage(
        Element::Fire,
        target,
        AttackType::Direct,
        times(ratio, share),
    )];
    if let Some(break_damage) = b.break_damage {
        let base = rules.map_or_else(|| n(stance), |r| add(n(stance), r.stance.clone()));
        effects.push(Effect::DynamicElementalToughness {
            amount: times(base, share),
            hits: 1,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: if b.eidolons >= 6 { 1. } else { 0.5 },
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

/// 普攻和战技各五段，速度提供的基础削韧分别加入主目标与邻位，再乘段权重。
pub(super) fn enhanced(b: &CharacterBuild, rules: Option<&Rules>, skill: bool) -> Action {
    let (basic, steps) = levels(b);
    let mut effects = vec![Effect::Heal {
        scale: Scale::MaxHp,
        ratio: if skill { 0.25 } else { 0.2 },
        flat: 0.,
        target: SelfUnit,
    }];
    let pierce = skill && b.eidolons >= 1;
    if pierce {
        effects.push(grant(PIERCE, SelfUnit));
    }
    if skill {
        effects.push(grant(FIRE_WEAKNESS, AbilityTarget));
        effects.push(splash(vec![grant(FIRE_WEAKNESS, ContextTarget)]));
    }
    if b.traces.b2 {
        effects.push(super_break(b));
    }
    effects.push(grant(VULNERABLE, AbilityTarget));
    if skill {
        effects.push(splash(vec![grant(VULNERABLE, ContextTarget)]));
    }
    let ratio = if skill {
        add(
            n(1. + 0.1 * steps),
            times(
                Expr::Minimum {
                    left: break_effect(b).into(),
                    right: n(3.6).into(),
                },
                0.2,
            ),
        )
    } else {
        n(basic * 2.)
    };
    let mut segments = Vec::new();
    for share in [0.15, 0.15, 0.15, 0.15, 0.4] {
        let mut hits = hit(
            b,
            rules,
            AbilityTarget,
            ratio.clone(),
            if skill { 30. } else { 15. },
            share,
        );
        if skill {
            hits.push(splash(hit(
                b,
                rules,
                ContextTarget,
                times(ratio.clone(), 0.5),
                15.,
                share,
            )));
        }
        segments.push(Effect::AttackSegment { effects: hits });
    }
    effects.push(Effect::AttackInstance { effects: segments });
    effects.push(Effect::RevokeModifier {
        id: VULNERABLE.into(),
    });
    if b.traces.b2 {
        effects.push(remove(SUPER));
    }
    if pierce {
        effects.push(remove(PIERCE));
    }
    if rules.is_some() {
        effects.push(Effect::Energy {
            amount: if skill { 15. } else { 10. },
            target: SelfUnit,
        });
    }
    Action {
        id: if skill {
            ENHANCED_SKILL
        } else {
            ENHANCED_BASIC
        }
        .into(),
        kind: if skill {
            ActionKind::Skill
        } else {
            ActionKind::Basic
        },
        sp_cost: if skill && !pierce { 1 } else { 0 },
        sp_gain: if skill { 0 } else { 1 },
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 本体启动独立计时条。前台终结技与强化攻击共用行迹档位。
pub(super) fn ultimate(b: &CharacterBuild, rules: Option<&Rules>) -> Action {
    let mut effects = vec![];
    if let Some(rules) = rules {
        if b.traces.b2 {
            effects.push(super_break(b));
        }
        effects.extend(rules.ultimate.iter().cloned());
        if b.traces.b2 {
            effects.push(remove(SUPER));
        }
    } else {
        effects.extend([
            remove(GUARD),
            grant(COMBUSTION, SelfUnit),
            set(DELAYS.name(), n(0.)),
            timer(n(10000. / 70.)),
            Effect::Advance {
                fraction: 1.,
                target: SelfUnit,
            },
        ]);
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 240.,
        energy_gain: 5.,
        effects,
    }
}
