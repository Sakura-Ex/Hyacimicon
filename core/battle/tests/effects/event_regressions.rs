use crate::common;
use battle_core::{diagnostics::simulate, model::*};
use common::*;

fn energy(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}
fn hook(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}
fn expiring(mut t: Trigger, event: BattleEvent, duration: u32) -> Trigger {
    t.expires_on = Some(event);
    t.duration = duration;
    t
}
fn run(s: Scenario) -> BattleResult {
    simulate(&s, 7, true).unwrap()
}

#[test]
fn nested_hits_resume_in_declaration_order_after_expiry() {
    let mut s = scenario(
        vec![
            unit(UnitId(0), 200.0),
            unit(UnitId(1), 100.0),
            unit(UnitId(2), 100.0),
        ],
        vec![vec![unit(UnitId(3), 100.0)]],
    );
    s.max_actions = 1;
    let hit = || damage(1.0, Target::AllEnemies);
    let mut once = hook(UnitId(1), BattleEvent::Hit, vec![hit()]);
    once.uses = 1;
    s.mechanics.triggers = vec![
        hook(UnitId(0), BattleEvent::BattleStart, vec![hit()]),
        once,
        hook(UnitId(2), BattleEvent::TurnEnd, vec![]),
        expiring(
            hook(UnitId(0), BattleEvent::Hit, vec![]),
            BattleEvent::BattleStart,
            1,
        ),
        hook(UnitId(2), BattleEvent::Hit, vec![]),
        hook(UnitId(1), BattleEvent::BattleStart, vec![]),
    ];
    let result = run(s);
    let order: Vec<_> = result
        .events
        .iter()
        .take_while(|e| e.kind != "action")
        .filter(|e| e.kind == "trigger")
        .map(|e| e.actor.clone())
        .collect();
    // 内层命中先触发 c，外层命中再触发 c，最后回到开战事件的 b。
    assert_eq!(
        order,
        [
            EventId::Unit(UnitId(0)),
            EventId::Unit(UnitId(1)),
            EventId::Unit(UnitId(2)),
            EventId::Unit(UnitId(2)),
            EventId::Unit(UnitId(1))
        ]
    );
}

#[test]
fn own_death_listener_runs_but_dead_owner_ignores_nested_other_death() {
    let mut e = unit(UnitId(2), 200.0);
    e.actions = vec![action("kill", vec![damage(1000.0, Target::EnemyLowestHp)])];
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0), unit(UnitId(1), 1.0)],
        vec![vec![e]],
    );
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::Death,
            vec![
                damage(1000.0, Target::AllEnemies),
                energy(7.0, Target::AllAllies),
            ],
        ),
        hook(
            UnitId(0),
            BattleEvent::ActionEnd,
            vec![energy(99.0, Target::AllAllies)],
        ),
    ];
    let r = run(s);
    assert_eq!(r.outcome, Outcome::Victory);
    close(state(&r, UnitId(0)).hp, 0.0);
    close(state(&r, UnitId(2)).hp, 0.0);
    close(state(&r, UnitId(1)).energy, 7.0);
    assert_eq!(r.events.iter().filter(|e| e.kind == "death").count(), 2);
}

#[test]
fn global_lifetimes_expire_all_present_owners_before_any_nested_callback() {
    for global in [
        BattleEvent::BattleStart,
        BattleEvent::WaveStart,
        BattleEvent::CycleEnd,
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.0), unit(UnitId(1), 100.0)],
            vec![vec![unit(UnitId(2), 100.0)]],
        );
        s.max_av = 300.0;
        s.max_actions = 3;
        s.mechanics.cycles = vec![50.0, 250.0];
        let mut attack = hook(UnitId(0), global, vec![damage(1.0, Target::AllEnemies)]);
        attack.uses = 1;
        s.mechanics.triggers.push(attack);
        for owner in [UnitId(0), UnitId(1), UnitId(2)] {
            let mut t = hook(
                owner,
                BattleEvent::ActionEnd,
                vec![energy(7.0, Target::SelfUnit)],
            );
            t.subject = Some(owner.into());
            s.mechanics.triggers.push(expiring(t, global, 1));
        }
        s.mechanics.triggers.push(expiring(
            hook(
                UnitId(1),
                BattleEvent::Hit,
                vec![energy(11.0, Target::SelfUnit)],
            ),
            global,
            1,
        ));
        let r = run(s);
        for owner in [UnitId(0), UnitId(1), UnitId(2)] {
            close(state(&r, owner).energy, 0.0);
        }
    }
}

#[test]
fn unit_lifetime_ticks_only_on_its_owner_event() {
    let mut s = scenario(
        vec![unit(UnitId(0), 150.0), unit(UnitId(1), 100.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 2;
    s.mechanics.triggers = vec![expiring(
        hook(
            UnitId(1),
            BattleEvent::ActionEnd,
            vec![energy(7.0, Target::SelfUnit)],
        ),
        BattleEvent::TurnStart,
        1,
    )];
    let r = run(s);
    close(state(&r, UnitId(1)).energy, 7.0);
}

#[test]
fn future_wave_owner_does_not_expire_before_entry() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action("kill", vec![damage(1000.0, Target::AllEnemies)])];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0)], vec![unit(UnitId(2), 1.0)]],
    );
    s.max_av = 300.0;
    s.max_actions = 1;
    s.mechanics.cycles = vec![50.0, 250.0];
    s.mechanics.triggers = vec![expiring(
        hook(
            UnitId(2),
            BattleEvent::WaveStart,
            vec![energy(7.0, Target::SelfUnit)],
        ),
        BattleEvent::CycleEnd,
        1,
    )];
    let r = run(s);
    close(state(&r, UnitId(2)).energy, 7.0);
}

#[test]
fn nested_hit_settles_each_death_once_and_keeps_remaining_action_effects() {
    for outer_hit in [1.0, 1000.0] {
        let mut a = unit(UnitId(0), 100.0);
        a.actions = vec![action(
            "aoe",
            vec![
                damage(outer_hit, Target::AllEnemies),
                energy(5.0, Target::SelfUnit),
            ],
        )];
        let mut s = scenario(
            vec![a],
            vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]],
        );
        let mut hit = hook(
            UnitId(0),
            BattleEvent::Hit,
            vec![damage(1000.0, Target::AllEnemies)],
        );
        hit.uses = 1;
        s.mechanics.triggers = vec![
            hit,
            hook(
                UnitId(0),
                BattleEvent::Death,
                vec![energy(7.0, Target::SelfUnit)],
            ),
        ];
        let r = run(s.clone());
        close(state(&r, UnitId(0)).energy, 19.0);
        for victim in [UnitId(1), UnitId(2)] {
            close(state(&r, victim).hp, 0.0);
            assert_eq!(
                r.events
                    .iter()
                    .filter(|e| e.kind == "death" && e.actor == EventId::Unit(victim))
                    .count(),
                1
            );
        }
        let losses: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "hp_loss")
            .map(|e| e.amount.unwrap())
            .collect();
        assert_eq!(
            losses,
            if outer_hit == 1.0 {
                vec![1.0, 999.0, 1000.0]
            } else {
                vec![1000.0, 1000.0]
            }
        );
        let quiet = simulate(&s, 7, false).unwrap();
        close(state(&quiet, UnitId(0)).energy, 19.0);
    }
}

#[test]
fn nested_break_revalidates_remaining_targets_after_immediate_kills() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "break",
        vec![
            Effect::Toughness {
                amount: 30.0,
                target: Target::AllEnemies,
            },
            energy(5.0, Target::SelfUnit),
        ],
    )];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]],
    );
    for victim in [UnitId(1), UnitId(2)] {
        s.mechanics.toughness.insert(victim, 30.0);
    }
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::Break,
            vec![damage(1000.0, Target::AllEnemies)],
        ),
        hook(
            UnitId(0),
            BattleEvent::Death,
            vec![energy(7.0, Target::SelfUnit)],
        ),
    ];
    let r = run(s);
    assert_eq!(r.events.iter().filter(|e| e.kind == "break").count(), 1);
    close(state(&r, UnitId(2)).toughness, 30.0);
    close(state(&r, UnitId(0)).energy, 19.0);
}

#[test]
fn revival_allows_a_new_death_transition_on_the_next_hit() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "two_hits",
        vec![
            damage(1000.0, Target::AllEnemies),
            damage(1000.0, Target::AllEnemies),
        ],
    )];
    let mut e = unit(UnitId(1), 1.0);
    e.revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 10.0,
    });
    let mut s = scenario(vec![a], vec![vec![e]]);
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.mechanics.triggers = vec![hook(
        UnitId(1),
        BattleEvent::Death,
        vec![energy(7.0, Target::AllEnemies)],
    )];
    let r = run(s);
    close(state(&r, UnitId(0)).energy, 14.0);
    close(state(&r, UnitId(1)).hp, 0.0);
    assert_eq!(state(&r, UnitId(1)).revivals_left, 0);
    assert_eq!(r.events.iter().filter(|e| e.kind == "death").count(), 2);
    assert_eq!(r.events.iter().filter(|e| e.kind == "revive").count(), 1);
    close(r.penalty_av, 10.0);
}
