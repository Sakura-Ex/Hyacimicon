use crate::common::*;
use battle_core::{engine::simulate, model::*};

#[test]
fn pending_zero_target_survives_successful_chance_only() {
    for event in [BattleEvent::HpLost, BattleEvent::BeforeIncapacitation] {
        for (gate, rate, saved) in [
            (None, 1., true),
            (Some(Target::EventTarget), 1., true),
            (Some(Target::SelfUnit), 1., true),
            (Some(Target::EventTarget), 0., false),
            (Some(Target::AllAllies), 1., false),
        ] {
            let hero = unit("h", 1.);
            let mut s = scenario(vec![hero], vec![vec![unit("e", 100.)]]);
            s.mechanics.currency_wars_revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 5.,
            });
            s.max_actions = 1;
            s.waves[0][0].actions = vec![action("kill", vec![damage(1200., Target::AllEnemies)])];
            let restore = Effect::RestoreEventHp { fraction: 0.3 };
            let effects = match gate {
                None => vec![restore],
                Some(target) => vec![Effect::Chance {
                    chance: Chance::Fixed(rate),
                    target,
                    effects: vec![restore],
                }],
            };
            s.mechanics.triggers.push(Trigger {
                owner: "h".into(),
                subject: Some("h".into()),
                event,
                action: None,
                uses: 1,
                duration: 0,
                expires_on: None,
                effects,
            });
            let r = simulate(&s, 5).unwrap();
            let u = state(&r, "h");
            close(u.hp, if !saved { 500. } else { 300. });
            assert_eq!(u.revivals_left, u8::from(saved));
        }
    }
}

#[test]
fn control_ticks_on_each_holders_turn() {
    for speeds in [[100., 80.], [80., 100.]] {
        let mut s = scenario(
            vec![unit("h", 200.)],
            vec![vec![unit("fast", speeds[0]), unit("fast", speeds[1])]],
        );
        s.mechanics.queue_capacity = Some(2);
        s.max_av = 140.;
        let lock = crate::common::restrict_turn(
            &mut s,
            "lock",
            Permission::Action,
            Target::AllEnemies,
            None,
        );
        let mut skill = action("lock", vec![lock]);
        skill.sp_cost = 1;
        s.ally_skill_points.initial = 1;
        s.allies[0].actions = vec![skill, idle()];
        for u in &mut s.waves[0] {
            u.actions = vec![action("reply", vec![damage(100., Target::AllEnemies)])];
        }
        let r = simulate(&s, 5).unwrap();
        close(state(&r, "h").hp, 1000.);
    }
}
#[test]
fn same_id_listeners_expire_on_their_own_turn_and_refresh_next_wave() {
    for across_waves in [false, true] {
        let e = unit("e", 100.);
        let mut s = scenario(
            vec![unit("h", 80.)],
            if across_waves {
                vec![vec![e.clone()], vec![e]]
            } else {
                vec![vec![e.clone(), e]]
            },
        );
        if !across_waves {
            s.mechanics.queue_capacity = Some(1);
        }
        s.allies[0].actions = vec![action("kill", vec![damage(1200., Target::AllEnemies)])];
        s.max_av = 260.;
        s.mechanics.triggers.push(Trigger {
            owner: "e".into(),
            subject: Some("e".into()),
            event: BattleEvent::TurnStart,
            action: None,
            uses: 0,
            duration: 1,
            expires_on: Some(BattleEvent::TurnEnd),
            effects: vec![damage(100., Target::AllEnemies)],
        });
        let r = simulate(&s, 5).unwrap();
        close(state(&r, "h").hp, 800.);
    }
}

#[test]
fn refill_gets_own_turn_listener() {
    for same in [false, true] {
        let id = if same { "a" } else { "b" };
        let mut s = scenario(
            vec![unit("h", 200.)],
            vec![vec![unit("a", 100.), unit(id, 100.)]],
        );
        s.mechanics.queue_capacity = Some(1);
        s.max_av = 160.;
        let mut skill = action("kill", vec![damage(1200., Target::AllEnemies)]);
        skill.sp_cost = 1;
        s.ally_skill_points.initial = 1;
        s.allies[0].actions = vec![skill, idle()];
        s.mechanics.triggers.push(Trigger {
            owner: id.into(),
            subject: Some(id.into()),
            event: BattleEvent::TurnStart,
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects: vec![damage(100., Target::AllEnemies)],
        });
        let r = simulate(&s, 5).unwrap();
        close(state(&r, "h").hp, 900.);
    }
}
#[test]
fn short_and_long_target_lists_keep_every_instance_and_the_last_taunt_candidate() {
    for count in [1, 5, 6, 7, 15] {
        let mut enemies = vec![unit("copy", 1.); count];
        for enemy in &mut enemies[..count - 1] {
            enemy.stats.taunt = 0.;
        }
        let mut s = scenario(vec![unit("hero", 100.)], vec![enemies]);
        s.max_actions = 1;
        s.mechanics.triggers.push(Trigger {
            owner: "copy".into(),
            subject: None,
            event: BattleEvent::BattleStart,
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects: vec![Effect::Energy {
                amount: 7.,
                target: Target::SelfUnit,
            }],
        });
        s.allies[0].actions = vec![action(
            "hit",
            vec![
                damage(10., Target::AllEnemies),
                damage(20., Target::EnemyRandomTaunt),
            ],
        )];
        let r = simulate(&s, 5).unwrap();
        assert_eq!(r.units.len(), count + 1);
        for (i, enemy) in r.units.iter().enumerate().skip(1) {
            close(enemy.energy, 7.);
            close(enemy.hp, if i == count { 970. } else { 990. });
        }
    }
}

#[test]
fn same_id_self_other_and_global_listeners_have_independent_uses() {
    for (event, subject) in [
        (BattleEvent::TurnStart, Some("e")),
        (BattleEvent::TurnStart, Some("h")),
        (BattleEvent::BattleStart, None),
    ] {
        let mut s = scenario(
            vec![unit("h", 90.)],
            vec![vec![unit("e", 100.), unit("e", 80.)]],
        );
        s.mechanics.queue_capacity = Some(2);
        s.max_av = 260.;
        s.mechanics.triggers.push(Trigger {
            owner: "e".into(),
            subject: subject.map(str::to_owned),
            event,
            action: None,
            uses: 1,
            duration: 0,
            expires_on: None,
            effects: vec![damage(100., Target::AllEnemies)],
        });
        let r = simulate(&s, 5).unwrap();
        close(state(&r, "h").hp, 800.);
    }
}

#[test]
fn a_future_enemy_cannot_receive_an_allied_listener_by_reusing_its_id() {
    let mut s = scenario(
        vec![unit("hero", 100.)],
        vec![vec![unit("enemy", 1.)], vec![unit("enemy", 1.)]],
    );
    s.allies[0].actions = vec![action("hit", vec![damage(600., Target::AllEnemies)])];
    s.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        subject: Some("hero".into()),
        event: BattleEvent::HpLost,
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::Energy {
            amount: 17.,
            target: Target::SelfUnit,
        }],
    });
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").hp, 1000.);
    let second = r
        .units
        .iter()
        .find(|u| u.id == "enemy" && u.hp > 0.)
        .unwrap();
    close(second.hp, 400.);
    close(second.energy, 0.);
    s.waves[1][0].id = "hero".into();
    assert!(simulate(&s, 42).is_err());
}
