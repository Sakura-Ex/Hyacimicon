//! 好活抵挡和额外回合使用同一批资源。核对上限、目标与暂借点数的回收时机。
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession},
    expression::Expression,
    model::*,
};

const OWNER: UnitId = UnitId(0);
const OTHER: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn capture(key: &str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn base() -> Scenario {
    let mut owner = unit(OWNER, 100.);
    owner.actions.push(Action {
        kind: ActionKind::Elation,
        ..action("elation", vec![Effect::GainPunchlines { amount: 2. }])
    });
    let mut s = scenario(vec![owner, unit(OTHER, 1.)], vec![vec![unit(FOE, 200.)]]);
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: OWNER,
            action: "elation".into(),
            promoted_action: None,
            number: 1,
        }],
        ..Default::default()
    });
    s.mechanics.banger_guards.insert(
        OWNER,
        BangerGuard {
            max_banger: 50.,
            promoted_max_banger: 75.,
            value_per_banger: 10.,
            damage_ratio: 0.6,
            front_only: false,
            scale_with_shield: false,
        },
    );
    s.max_av = 110.;
    s.max_actions = 5;
    s.mechanics.dynamic_values.insert(
        OWNER,
        ["start", "protected", "after", "punch", "remaining", "again"]
            .map(|key| (key.into(), 0.))
            .into(),
    );
    s
}
fn trigger(s: &mut Scenario, event: BattleEvent, effects: Vec<Effect>) {
    s.mechanics
        .register_trigger(Trigger::new(OWNER, event, effects));
}
fn value(r: &BattleResult, key: &str) -> f64 {
    state(r, OWNER).dynamic_values[&key.into()]
}

#[test]
fn damage_spends_fractional_points_and_exhaustion_uses_only_the_remaining_capacity() {
    for (hit, taken, left) in [(75., 30., 15.5), (400., 200., 0.)] {
        let mut s = base();
        s.max_av = 55.;
        s.waves[0][0].actions = vec![action("hit", vec![damage(hit, Target::EnemyLowestHp)])];
        s.allies[1].initial_hp = 950.;
        trigger(
            &mut s,
            BattleEvent::BattleStart,
            vec![capture("start", Expression::Banger)],
        );
        trigger(
            &mut s,
            BattleEvent::AfterAttack,
            vec![capture("after", Expression::Banger)],
        );
        let r = simulate(&s, 42).unwrap();
        close(value(&r, "start"), 20.);
        close(value(&r, "after"), left);
        close(state(&r, OTHER).hp, 950. - taken);
        close(state(&r, OWNER).hp, 1000.);
    }
}

#[test]
fn the_pool_is_shared_in_hit_order_and_scaling_belongs_to_the_source() {
    for (scale, first, second) in [(false, 920., 880.), (true, 920., 920.)] {
        let mut s = base();
        s.max_av = 55.;
        s.allies[0].stats.shield_bonus = 1.;
        s.mechanics
            .banger_guards
            .get_mut(&OWNER)
            .unwrap()
            .scale_with_shield = scale;
        s.waves[0][0].actions = vec![action("aoe", vec![damage(200., Target::AllEnemies)])];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, OWNER).hp, first);
        close(state(&r, OTHER).hp, second);
    }
}

#[test]
fn ordinary_turns_do_not_expire_the_guard_or_exceed_its_cap() {
    let mut s = base();
    s.waves[0][0].stats.speed = 1.;
    s.max_av = 410.;
    trigger(
        &mut s,
        BattleEvent::BattleStart,
        vec![Effect::GainBanger { amount: 200. }],
    );
    s.allies[0].actions[0] = action(
        "measure",
        vec![capture(
            "remaining",
            Expression::TargetBanger {
                target: Target::SelfUnit,
            },
        )],
    );
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 4);
    close(value(&r, "remaining"), 50.);
}

#[test]
fn extra_turn_balances_are_shared_with_expressions_and_only_temporary_amounts_expire() {
    let mut s = base();
    s.waves[0][0].stats.speed = 1.;
    trigger(
        &mut s,
        BattleEvent::BattleStart,
        vec![Effect::RequestElationTurn {
            priority: InsertActionPriority::Normal,
            target: Target::SelfUnit,
            bonus: ElationTurnBonus {
                banger: 8.,
                punchlines: 12.,
                promoted_banger_retention: 0.1,
                promoted_punchline_retention: 0.1,
            },
        }],
    );
    trigger(
        &mut s,
        BattleEvent::ExtraTurnStart,
        vec![
            capture("protected", Expression::Banger),
            capture("punch", Expression::Punchlines),
            Effect::GainBanger { amount: 2. },
            Effect::GainPunchlines { amount: 3. },
        ],
    );
    s.allies[0].actions[0] = action(
        "measure",
        vec![
            capture("after", Expression::Banger),
            capture("again", Expression::Punchlines),
        ],
    );
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(value(&r, "protected"), 28.);
    close(value(&r, "punch"), 13.);
    close(value(&r, "after"), 22.);
    close(value(&r, "again"), 4.);
}

#[test]
fn invalid_guards_cannot_enter_a_battle() {
    for case in 0..6 {
        let mut s = base();
        let g = s.mechanics.banger_guards.get_mut(&OWNER).unwrap();
        match case {
            0 => g.max_banger = 0.,
            1 => g.promoted_max_banger = 49.,
            2 => g.damage_ratio = 1.01,
            3 => g.value_per_banger = -1.,
            4 => g.value_per_banger = f64::INFINITY,
            _ => s.mechanics.aha_moment = None,
        }
        assert!(BattleSession::new(&s, 42).is_err(), "{case}");
    }
}
