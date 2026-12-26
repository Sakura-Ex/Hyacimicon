//! 位面饰品的触发时点与实时门槛。
use super::*;

#[test]
fn vonwacq_checks_live_speed_only_at_battle_start() {
    for (speed, distance) in [(119., 10000.), (120., 6000.), (121., 6000.)] {
        let mut s = dressed("101", "308", speed);
        s.allies[0].actions[0].energy_gain = 20.;
        s.allies[0].actions[0].effects = vec![Effect::Energy {
            amount: 10.,
            target: Target::SelfUnit,
        }];
        let result = settle(&s);
        close(result.elapsed_av, distance / speed);
        close(state(&result, UnitId(0)).energy, 31.);
        assert_eq!(result.ally_skill_points, 4);
    }
    for (priority, expected) in [
        (priority::EnterBattle::EarlyBuff, 50.),
        (priority::EnterBattle::LateBuff, 10000. / 120.),
    ] {
        let mut s = dressed("synthetic-outer", "308", 119.);
        s.mechanics.register_trigger_at(
            priority as i32,
            Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Speed {
                    value: 120.,
                    target: Target::SelfUnit,
                }],
            ),
        );
        close(settle(&s).elapsed_av, expected);
    }
}

fn personal_shield(scale: Scale) -> Effect {
    Effect::Shield {
        scale,
        ratio: 1.,
        flat: 0.,
        max_total: 5000.,
        duration_turns: 2,
        target: Target::SelfUnit,
    }
}

#[test]
fn station_rechecks_speed_and_uses_base_attack() {
    // 角色和光锥攻击白值 20 + 2。固定加成不能再吃百分比。
    for (initial, new_speed, rate) in [
        (119., 119., 0.12),
        (100., 120., 0.24),
        (121., 119., 0.12),
        (120., 260., 0.24),
    ] {
        let mut s = dressed("synthetic-outer", "301", initial);
        s.allies[0].stats.attack += 11.;
        s.allies[0].actions[0].effects = vec![
            Effect::Speed {
                value: new_speed,
                target: Target::SelfUnit,
            },
            personal_shield(Scale::Attack),
        ];
        close(
            state(&settle(&s), UnitId(0)).shield,
            22. * (1. + rate) + 11.,
        );
    }
}
