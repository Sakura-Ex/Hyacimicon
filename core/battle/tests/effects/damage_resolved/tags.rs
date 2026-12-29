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
