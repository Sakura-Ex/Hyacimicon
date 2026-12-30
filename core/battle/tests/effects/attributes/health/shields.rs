//! 个人盾和队伍盾的增减都会改变实时速度。通过回调和后续效果读取结算后的上限。
use super::*;
use battle_core::expression::TargetHealthField;

const HERO: UnitId = UnitId(0);
const OWN: Target = Target::SelfUnit;

fn shield_scene() -> Scenario {
    let mut s = setup();
    let speed = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        E::TargetHealth {
            target: OWN,
            field: TargetHealthField::Shield,
        },
    );
    let threshold = speed_threshold(&mut s, OWN);
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BattleStart,
        vec![speed, threshold],
    ));
    s
}

fn layer(amount: f64, turns: u16) -> Effect {
    Effect::LayeredShield {
        key: 1,
        amount: num(amount),
        max_total: num(100.),
        mode: ShieldMode::Replace,
        duration_turns: turns,
        target: OWN,
    }
}

fn observe(s: &mut Scenario, event: BattleEvent, key: &str) {
    s.mechanics
        .register_trigger(Trigger::new(HERO, event, vec![save(key, E::MaxHp)]));
}

#[test]
fn shield_gain_updates_health_before_the_notification_and_the_next_effect() {
    for shield in [
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            max_total: 100.,
            duration_turns: 2,
            target: OWN,
        },
        Effect::TeamShield {
            key: 2,
            amount: num(100.),
        },
    ] {
        let mut s = shield_scene();
        s.allies[0].actions = vec![action("protect", vec![shield, save("after", E::MaxHp)])];
        for listen in [false, true] {
            if listen {
                observe(&mut s, BattleEvent::ShieldGained, "during");
            }
            let r = simulate(&s, 1).unwrap();
            let u = state(&r, HERO);
            assert_eq!((u.shield, u.speed, u.max_hp), (100., 200., 1500.));
            assert_eq!(u.dynamic_values[&"after".into()], 1500.);
            if listen {
                assert_eq!(u.dynamic_values[&"during".into()], 1500.);
            }
        }
    }
}

#[test]
fn a_smaller_replacement_in_the_gain_callback_clamps_hp_without_a_second_gain() {
    let mut s = shield_scene();
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::ShieldGained,
        vec![
            save("initial", E::MaxHp),
            fill(),
            layer(50., 2),
            save("replaced", E::MaxHp),
            save(
                "gain",
                E::Event {
                    field: EventValue::ShieldAmount,
                },
            ),
        ],
    ));
    s.allies[0].actions = vec![action("protect", vec![layer(100., 2)])];
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, HERO);
    let v = &u.dynamic_values;
    assert_eq!(
        (
            v[&"initial".into()],
            v[&"replaced".into()],
            v[&"gain".into()]
        ),
        (1500., 1000., 100.)
    );
    assert_eq!(
        (u.shield, u.speed, u.max_hp, u.hp),
        (50., 150., 1000., 1000.)
    );
}

#[test]
fn expiring_shield_updates_the_panel_before_the_expiry_callback() {
    let mut s = shield_scene();
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BattleStart,
        vec![layer(100., 1), fill()],
    ));
    observe(&mut s, BattleEvent::ShieldExpired, "expired");
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, HERO);
    assert_eq!(u.dynamic_values[&"expired".into()], 1000.);
    assert_eq!(
        (u.shield, u.speed, u.max_hp, u.hp),
        (0., 100., 1000., 1000.)
    );
}

#[test]
fn shield_only_hits_refresh_the_panel_before_hit_and_break_callbacks() {
    for (damage_taken, left) in [(50., 50.), (100., 0.)] {
        let mut s = shield_scene();
        observe(&mut s, BattleEvent::Hit, "hit");
        observe(&mut s, BattleEvent::ShieldBroken, "broken");
        s.allies[0].actions = vec![action(
            "absorb",
            vec![layer(100., 2), fill(), damage(damage_taken, OWN)],
        )];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, HERO);
        assert_eq!(
            (u.shield, u.speed, u.max_hp, u.hp),
            (left, 100. + left, 1000., 1000.)
        );
        assert_eq!(u.dynamic_values[&"hit".into()], 1000.);
        assert_eq!(
            u.dynamic_values.get(&"broken".into()).copied(),
            (left == 0.).then_some(1000.)
        );
    }
}

#[test]
fn losing_the_team_shield_source_refreshes_surviving_allies() {
    let mut s = shield_scene();
    let source = UnitId(1);
    s.allies.push(unit(source, 1.));
    number_enemies(&mut s);
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::ShieldGained,
        vec![save("covered", E::MaxHp), fill()],
    ));
    s.mechanics.register_trigger(Trigger::new(
        source,
        BattleEvent::BattleStart,
        vec![
            Effect::TeamShield {
                key: 2,
                amount: num(100.),
            },
            Effect::ForceDefeatSelf,
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, HERO);
    assert_eq!(u.dynamic_values[&"covered".into()], 1500.);
    assert_eq!(
        (u.shield, u.speed, u.max_hp, u.hp),
        (0., 100., 1000., 1000.)
    );
}
