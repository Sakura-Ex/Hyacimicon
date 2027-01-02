use super::*;
use crate::{Health, tests::state};

#[test]
fn plane_and_level_rewards_share_progress_across_source_changes() {
    let mut run = state();
    let origin = crate::environment::EnvironmentId {
        season: 2,
        portal_id: 138,
    };
    let env = run.bind_effects(
        EffectSource::Environment(origin),
        &[Effect::On(Trigger::LevelEntryXp {
            minimum: 8,
            entries: 3,
            xp: 12,
        })],
    );
    run.bind_effects(
        EffectSource::Equipment(111),
        &[
            Effect::On(Trigger::LevelEntryXp {
                minimum: 8,
                entries: 1,
                xp: 2,
            }),
            Effect::On(Trigger::PlaneItems(1, Reward::Equipment(444, 1))),
        ],
    );
    run.grant_plane_items(0, &mut |_| panic!());
    assert!(run.items.equipment().is_empty());
    run.grant_level_entry_xp();
    assert!(run.set_shop_progress(8, 0));
    run.grant_level_entry_xp();
    assert_eq!(run.economy.experience(), 14);
    run.set_effect_active(env, false);
    run.grant_plane_items(1, &mut |_| panic!());
    assert_eq!(run.items.equipment()[0].definition_id, 444);
    run.grant_level_entry_xp();
    assert_eq!(run.economy.experience(), 14);
    run.set_effect_active(env, true);
    run.grant_level_entry_xp();
    run.grant_level_entry_xp();
    run.grant_level_entry_xp();
    assert_eq!(run.economy.experience(), 38);
}

#[test]
fn removing_cover_preserves_an_independent_pause() {
    let mut run = state();
    let h = run.bind_effects(
        EffectSource::Spotlight(3),
        &[Effect::Modify(Modifier::InterestCap(9))],
    );
    assert!(run.set_effect_active(h, false));
    assert_eq!(run.effects.status(h), Some(EffectStatus::Suspended));
    run.suppress_effect(h, true);
    assert_eq!(run.effects.status(h), Some(EffectStatus::Suppressed));
    assert!(!run.set_effect_active(h, true));
    run.suppress_effect(h, false);
    assert!(!run.effects.active(h));
    assert!(run.set_effect_active(h, true));
    assert_eq!(run.effects.interest_cap(), 9);
    assert_eq!(run.effects.status(h), Some(EffectStatus::Active));
    let mut fork = run.clone();
    run.expire_effect(h);
    assert_eq!(run.effects.status(h), Some(EffectStatus::Expired));
    assert!(!run.set_effect_active(h, true));
    run.suppress_effect(h, true);
    run.suppress_effect(h, false);
    assert_eq!(run.effects.status(h), Some(EffectStatus::Expired));
    assert!(fork.effects.active(h));
    fork.suppress_effect(h, true);
    fork.retire_effect(h);
    fork.suppress_effect(h, false);
    assert_eq!(fork.effects.status(h), Some(EffectStatus::Retired));
    assert!(!fork.set_effect_active(h, true));
}

#[test]
fn highest_cap_returns_and_one_shot_grants_stay_spent() {
    let mut run = state();
    let lower = run.bind_effects(
        EffectSource::Equipment(1),
        &[Effect::Modify(Modifier::InterestCap(7))],
    );
    let higher = run.bind_effects(
        EffectSource::Equipment(2),
        &[Effect::Modify(Modifier::InterestCap(10))],
    );
    let initial = run.economy.coins();
    run.apply_effects(
        EffectSource::Advantage(42),
        &[
            Effect::Gold(7),
            Effect::On(Trigger::LevelEquipment(1, 999)),
            Effect::On(Trigger::AfterNodes(2, Reward::Equipment(888, 1))),
            Effect::Replace(Replacement::DisableInterest),
        ],
        &mut |_| panic!(),
    )
    .unwrap();
    let third = run.effects.records().last().unwrap().handle;
    assert_eq!(run.effects.interest_cap(), 0);
    assert_eq!(run.items.equipment().len(), 1);
    run.finish_investment_node(NodeKind::Battle, &mut |_| panic!());
    let fork = run.clone();
    assert!(run.set_effect_active(third, false));
    assert_eq!(run.effects.interest_cap(), 10);
    assert!(run.set_effect_active(higher, false));
    assert_eq!(run.effects.interest_cap(), 7);
    assert!(run.set_effect_active(lower, false));
    assert!(run.set_effect_active(lower, true));
    assert!(run.set_effect_active(third, true));
    assert!(run.set_effect_active(third, true));
    assert_eq!(run.effects.interest_cap(), 0);
    assert_eq!(run.economy.coins(), initial + 7);
    assert!(run.set_effect_active(third, false));
    run.finish_investment_node(NodeKind::Battle, &mut |_| panic!());
    run.finish_investment_node(NodeKind::Battle, &mut |_| panic!());
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        vec![999, 888]
    );
    assert_eq!(fork.items.equipment().len(), 1);
    assert_eq!(fork.effects.interest_cap(), 0);
    assert!(fork.effects.records().all(|record| record.active));
    assert_eq!(
        run.effects.records().map(|r| r.active).collect::<Vec<_>>(),
        [true, false, false]
    );
}

#[test]
fn counters_freeze_independently_and_resume_at_the_original_value() {
    let mut run = state();
    let effect = [Effect::On(Trigger::Income {
        gold: 3,
        entries: Some(2),
    })];
    let first = run.bind_effects(EffectSource::Spotlight(3), &effect);
    let mut fork = run.clone();
    let second = run.bind_effects(EffectSource::Spotlight(3), &effect);
    let on_fork = fork.bind_effects(EffectSource::Spotlight(3), &effect);
    fork.retire_effect(second);
    assert!(!fork.effects.active(second));
    assert!(fork.effects.active(on_fork));
    assert!(!fork.set_effect_active(second, false));
    assert!(!run.set_effect_active(on_fork, false));
    assert!(fork.set_effect_active(first, false));
    assert_eq!(
        fork.effects.records().map(|r| r.active).collect::<Vec<_>>(),
        [false, true]
    );
    assert_ne!(first, second);
    let gold = run.economy.coins();
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), gold + 6);
    assert!(run.set_effect_active(first, false));
    run.enter_investment_node(&mut |_| panic!());
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), gold + 9);
    run.set_effect_active(first, true);
    run.set_effect_active(second, false);
    run.set_effect_active(second, true);
    run.enter_investment_node(&mut |_| panic!());
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), gold + 12);
}

#[test]
fn rebuilding_does_not_restore_consumed_protection_or_duplicate_reports() {
    let mut run = state();
    run.set_health(Health {
        current: 20,
        maximum: 20,
    });
    let origin = EffectSource::Equipment(12);
    let protection = run.bind_effects(
        origin,
        &[
            Effect::On(Trigger::BeforeDefeat {
                hp: 1,
                xp: 0,
                gold: 0,
            }),
            Effect::On(Trigger::KillDrop(10)),
        ],
    );
    assert_eq!(run.effects.defeat_protection_source(), Some(origin));
    assert_eq!(run.effects.defeat_protection(), None);
    crate::effect::CombatHealth::preview(&run, 30, 0, 0).commit(&mut run);
    assert_eq!(run.health().current, 1);
    assert!(run.required_battle_stats().kills);
    run.set_effect_active(protection, false);
    assert!(!run.required_battle_stats().kills);
    run.set_effect_active(protection, true);
    assert!(run.required_battle_stats().kills);
    assert_eq!(run.effects.defeat_protection_source(), None);
    assert_eq!(
        crate::effect::CombatHealth::preview(&run, 30, 0, 0).remaining,
        0
    );
}
