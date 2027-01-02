//! 来源的变量从 0 变为 1 时，受益者的速度从 1 升至 2，超过速度为 1.5 的对手。
use super::*;

const SOURCE: UnitId = UnitId(0);
const HOLDER: UnitId = UnitId(1);
const RIVAL: UnitId = UnitId(2);

fn speed_scene() -> (Scenario, Effect) {
    let mut s = setup();
    s.waves[0][0].initial_hp = 900.;
    s.waves[0].push(unit(RIVAL, 1.5));
    s.mechanics
        .dynamic_values
        .insert(SOURCE, [("removed".into(), 0.)].into());
    let target = Target::EnemyLowestHp;
    let haste = timed_status(&mut s, "haste", StatusKind::Buff, 2, &[], None, target).unwrap();
    let rule = s
        .mechanics
        .modifier_definitions
        .get_mut("cw/status/haste")
        .unwrap();
    rule.properties = vec![PropertyChange {
        property: Property::conversion(Speed),
        value: E::Variable {
            key: "removed".into(),
        },
    }];
    (s, haste)
}

fn reward_fastest(amount: f64) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Fastest,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::Energy {
            amount,
            target: Target::ContextTarget,
        }],
    }
}

#[test]
fn change_listener_sees_converted_speed_before_a_nested_write() {
    let (mut s, haste) = speed_scene();
    let set = |value| Effect::SetDynamicValue {
        key: "removed".into(),
        target: Target::SelfUnit,
        value: num(value),
    };
    let effects = vec![reward_fastest(1.), set(0.)];
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::on_dynamic_value_change(SOURCE, "removed", effects)
    });
    s.allies[0].actions = vec![action("write", vec![haste, set(1.), reward_fastest(10.)])];

    let result = simulate(&s, 1).unwrap();
    close(state(&result, HOLDER).energy, 1.);
    close(state(&result, RIVAL).energy, 10.);
}

#[test]
fn dispel_count_updates_converted_speed_without_a_listener() {
    let (mut s, haste) = speed_scene();
    let target = Target::EnemyLowestHp;
    let mark = timed_status(&mut s, "mark", StatusKind::Debuff, 2, &[], None, target).unwrap();
    let dispel = Effect::DispelMatching {
        kind: StatusKind::Debuff,
        target,
        any_of: vec![],
        limit: None,
        include_defeated: false,
        count_key: Some("removed".into()),
    };
    // 第一次移除一个实例，第二次没有匹配项，计数回到零。
    let effects = vec![
        haste,
        mark,
        dispel.clone(),
        reward_fastest(1.),
        dispel,
        reward_fastest(10.),
    ];
    s.allies[0].actions = vec![action("dispel", effects)];

    let result = simulate(&s, 1).unwrap();
    close(state(&result, HOLDER).energy, 1.);
    close(state(&result, RIVAL).energy, 10.);
}
