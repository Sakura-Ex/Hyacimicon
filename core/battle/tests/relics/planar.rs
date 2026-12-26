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
