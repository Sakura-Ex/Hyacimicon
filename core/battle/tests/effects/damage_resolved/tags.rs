//! 标签跟随本次命中结果。嵌套监听器发起的伤害只读取自己的标签。
use super::*;

fn tagged(tag: u32, effects: Vec<Effect>) -> Effect {
    Effect::WithDamageTag { tag, effects }
}

fn when_tag(tag: u32, effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::DamageTag { tag },
        then_effects: effects,
        else_effects: vec![],
    }
}

#[test]
fn named_dot_keeps_its_tag_across_preview_and_resolution() {
    let dot = Effect::InstantDot {
        element: Element::Fire,
        ratio: 1.,
        target: Target::AllEnemies,
    };
    let mut s = scene(vec![tagged(0, vec![dot.clone()]), dot]);
    install_profiles(&mut s);
    for (event, amount) in [
        (BattleEvent::BeforeDamage, 1.),
        (BattleEvent::BeforeDotHit, 2.),
        (BattleEvent::DamageResolved, 4.),
    ] {
        s.mechanics.triggers.push(Trigger {
            subject: None,
            ..listen(event, vec![when_tag(0, vec![reward(amount)])])
        });
    }
    let r = simulate(&s, 9).unwrap();
    close(state(&r, UnitId(1)).hp, 980.);
    close(state(&r, UnitId(0)).energy, 7.);
}

#[test]
fn child_hits_override_the_tag_and_reactive_hits_start_untagged() {
    let hit = || damage(20., Target::AbilityTarget);
    let mut s = scene(vec![
        tagged(7, vec![hit(), tagged(8, vec![hit()]), hit()]),
        hit(),
    ]);
    s.mechanics.triggers = vec![
        Trigger {
            uses: 1,
            ..listen(
                BattleEvent::BeforeDamage,
                vec![when_tag(7, vec![damage(3., Target::AllEnemies)])],
            )
        },
        listen(
            BattleEvent::DamageResolved,
            vec![
                when_tag(7, vec![reward(1.)]),
                when_tag(8, vec![reward(10.)]),
            ],
        ),
    ];
    let r = simulate(&s, 8).unwrap();
    close(state(&r, UnitId(1)).hp, 917.);
    close(state(&r, UnitId(0)).energy, 12.);
}

/// 首次致死后在同一范围内恢复到 20 点，救援与死亡都应使用第二击。
#[test]
fn recovery_cancels_the_first_deferred_lethal_hit() {
    let mut s = scene(vec![Effect::DeferDeathSettlement {
        effects: vec![
            tagged(1, vec![damage(10., Target::AbilityTarget)]),
            Effect::SetHpFraction {
                fraction: 0.02,
                target: Target::AbilityTarget,
            },
            tagged(2, vec![damage(30., Target::AbilityTarget)]),
        ],
    }]);
    s.waves[0][0].initial_hp = 5.;
    s.mechanics.triggers = vec![
        Trigger::new(
            UnitId(0),
            BattleEvent::BeforeIncapacitation,
            vec![
                reward(1.),
                when_tag(2, vec![record("rescue", EventValue::HpLoss)]),
            ],
        ),
        Trigger::new(
            UnitId(0),
            BattleEvent::Death,
            vec![record("lethal", EventValue::HpLoss)],
        ),
    ];

    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.energy, 1.);
    close(hero.dynamic_values[&"rescue".into()], 20.);
    close(hero.dynamic_values[&"lethal".into()], 20.);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 25.);
}

#[test]
fn deferred_death_distinguishes_the_lethal_hit_from_the_running_attack_total() {
    let mut s = scene(vec![Effect::DeferDeathSettlement {
        effects: vec![
            damage(10., Target::AbilityTarget),
            damage(20., Target::AbilityTarget),
        ],
    }]);
    s.waves[0][0].initial_hp = 5.;
    s.mechanics.triggers.push(Trigger::new(
        UnitId(0),
        BattleEvent::Death,
        vec![
            record("total", EventValue::AttackDamage),
            record("victim", EventValue::TargetAttackDamage),
            record("actual", EventValue::HpLoss),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    let v = &state(&r, UnitId(0)).dynamic_values;
    close(v[&"total".into()], 30.);
    close(v[&"victim".into()], 10.);
    close(v[&"actual".into()], 5.);
}
