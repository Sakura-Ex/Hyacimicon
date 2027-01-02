//! 在玩家和双边分段会话中核对目标、受击响应和伤害的原始顺序。
use crate::common::*;
use battle_core::{
    diagnostics::Event,
    engine::{BattleSession, BattleStep},
    model::*,
};

const HERO: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const GUARD: UnitId = UnitId(2);

fn scene(strike: Effect) -> Scenario {
    let mut hero = unit(HERO, 200.);
    hero.actions = vec![action("strike", vec![strike])];
    let mut first = unit(FIRST, 1.);
    first.initial_hp = 700.;
    let mut s = scenario(vec![hero], vec![vec![first, unit(GUARD, 1.)]]);
    s.max_actions = 1;
    s
}

fn share(s: &mut Scenario) {
    let protection = timed_status(
        s,
        "share",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::AllAllies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/share".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        GUARD,
        BattleEvent::BattleStart,
        vec![
            protection,
            Effect::Shield {
                scale: Scale::Attack,
                flat: 5.,
                ratio: 0.,
                max_total: 5.,
                duration_turns: 2,
                target: Target::SelfUnit,
            },
        ],
    ));
}

fn play(session: &mut BattleSession<'_>) -> Vec<Event> {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, op) = (d.id, d.legal.first().cloned());
        session.submit(id, op).unwrap();
    }
    let events = session.interval_events().unwrap();
    assert!(events
        .iter()
        .enumerate()
        .all(|(i, e)| e.index as usize == i));
    events.to_vec()
}

fn ordered<'a>(events: &'a [Event], kinds: &[&str]) -> Vec<(&'a str, EventId)> {
    events
        .iter()
        .filter(|e| kinds.contains(&e.kind.as_str()))
        .map(|e| (e.kind.as_str(), e.target.clone().unwrap()))
        .collect()
}

#[test]
fn first_target_precedes_the_guards_share_and_shield_loss_without_a_lucky_roll() {
    let mut s = scene(damage(80., Target::EnemyLowestHp));
    share(&mut s);
    for mut session in [
        BattleSession::new_player(&s, 42).unwrap(),
        BattleSession::with_interval_events(&s, 42).unwrap(),
    ] {
        let events = play(&mut session);
        let result = session.into_result().unwrap();
        assert_eq!(
            (state(&result, FIRST).hp, state(&result, GUARD).hp),
            (660., 965.)
        );
        assert_eq!(
            ordered(
                &events,
                &[
                    "hit_target",
                    "lucky_hit",
                    "damage",
                    "shield_absorbed",
                    "hp_loss"
                ]
            ),
            [
                ("hit_target", FIRST.into()),
                ("damage", GUARD.into()),
                ("shield_absorbed", GUARD.into()),
                ("hp_loss", GUARD.into()),
                ("damage", FIRST.into()),
                ("shield_absorbed", FIRST.into()),
                ("hp_loss", FIRST.into()),
            ]
        );
    }
}

#[test]
fn each_target_follows_its_response_and_precedes_its_first_roll_across_forks() {
    let mut s = scene(Effect::Damage {
        scale: Scale::Attack,
        flat: 20.,
        ratio: 0.,
        hits: 2,
        can_crit: true,
        target: Target::AllEnemies,
    });
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        lucky_hit_rate: 1.,
        ..Default::default()
    });
    for id in [FIRST, GUARD] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(id.into()),
            ..Trigger::new(
                id,
                BattleEvent::BeforeBeingAttacked,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            )
        });
    }
    for split in [false, true] {
        if split {
            share(&mut s);
        }
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        assert!(matches!(player.advance().unwrap(), BattleStep::Decision(_)));
        let mut fork = player.fork().unwrap();
        let events = play(&mut player);
        assert_eq!(
            serde_json::to_value(play(&mut fork)).unwrap(),
            serde_json::to_value(&events).unwrap()
        );
        assert_eq!(
            ordered(&events, &["energy", "hit_target", "lucky_hit"]),
            [
                ("energy", FIRST.into()),
                ("hit_target", FIRST.into()),
                ("lucky_hit", FIRST.into()),
                ("energy", GUARD.into()),
                ("hit_target", GUARD.into()),
                ("lucky_hit", GUARD.into()),
                ("lucky_hit", FIRST.into()),
                ("lucky_hit", GUARD.into()),
            ],
            "split={split}"
        );
        if split {
            // 同一段的两个原目标都已确定，才开始扣第一份分摊。
            let first_damage = events.iter().position(|e| e.kind == "damage").unwrap();
            assert_eq!(
                events[..first_damage]
                    .iter()
                    .filter(|e| e.kind == "hit_target")
                    .count(),
                2
            );
        }
    }
}
