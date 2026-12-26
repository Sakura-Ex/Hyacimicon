//! 货币战争面板与基础伤害、暴击、护盾和随机流的组合。
use crate::common;
use battle_core::modifiers::CurrencyWarsProperty as CW;
use battle_core::{engine::simulate, model::*};
use common::*;

#[test]
fn cycle_boundary_can_change_the_next_round_without_touching_the_clock() {
    let mut s = duel(CurrencyWarsPanel {
        reductions: vec![0.2],
        ..Default::default()
    });
    s.max_av = 150.0;
    s.mechanics.cycles = vec![75.0, 75.0];
    s.max_actions = 2;
    s.waves[0][0].stats.speed = 1.0;
    let buff = war_buff(&mut s, "last_round", &[(CW::IndependentBonus, 0.5)]);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::CycleEnd,
        uses: 1,
        effects: vec![buff],
        action: None,
        subject: None,
        expires_on: None,
        duration: 0,
    });
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(1)).hp, 750.0);
    close(result.elapsed_av, 100.0);
    close(state(&result, UnitId(0)).damage_reduction, 0.2);
}

#[test]
fn two_negative_independent_factors_cannot_cancel_each_other() {
    let mut s = duel(CurrencyWarsPanel::default());
    let a = war_buff(&mut s, "a", &[(CW::IndependentBonus, -1.5)]);
    let b = war_buff(&mut s, "b", &[(CW::IndependentBonus, -1.5)]);
    s.allies[0].actions[0].effects = vec![a, b, damage(100.0, Target::AllEnemies)];
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("negative currency_wars independent multiplier"));
}

#[test]
fn current_stacks_replace_cached_factors_and_removal_restores_the_opening_panel() {
    let mut s = duel(CurrencyWarsPanel {
        damage_bonus: 0.2,
        basic_bonus: 0.1,
        ..Default::default()
    });
    let buff = war_buff(
        &mut s,
        "stack",
        &[(CW::DamageBonus, 0.1), (CW::BasicBonus, 0.1)],
    );
    let hit = damage(100.0, Target::AllEnemies);
    s.allies[0].actions[0].effects = vec![
        hit.clone(),
        buff.clone(),
        hit.clone(),
        buff,
        hit.clone(),
        Effect::RemoveModifier {
            id: "stack".into(),
            target: Target::SelfUnit,
            from_any_source: false,
        },
        hit,
    ];
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(1)).hp,
        1000.0 - 132.0 - 156.0 - 182.0 - 132.0,
    );
    s.mechanics.currency_wars.clear();
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 600.0);
}

#[test]
fn independent_sources_add_and_only_active_row_gains_strength() {
    let mut s = duel(CurrencyWarsPanel {
        independent_multiplier: 1.5,
        row: BattleRow::Back,
        ..Default::default()
    });
    let a = war_buff(
        &mut s,
        "a",
        &[
            (CW::IndependentBonus, 0.1),
            (CW::FrontStrengthBonus, 1.0),
            (CW::BackStrengthBonus, 0.25),
        ],
    );
    let b = war_buff(&mut s, "b", &[(CW::IndependentBonus, 0.5)]);
    s.allies[0].actions[0].effects = vec![a.clone(), a, b, damage(100.0, Target::AllEnemies)];
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(1)).hp,
        1000.0 - 100.0 * (1.5 + 0.2 + 0.5) * 1.5,
    );
}

#[test]
fn hit_listener_changes_the_next_hit_and_expiration_restores_lucky_rate() {
    use battle_core::modifiers::{Lifetime, TickUnit};
    let mut s = duel(CurrencyWarsPanel {
        lucky_hit_rate: 0.0,
        ..Default::default()
    });
    s.max_actions = 2;
    s.waves[0][0].stats.speed = 1.0;
    let buff = war_buff(
        &mut s,
        "luck",
        &[(CW::LuckyHitRate, 1.0), (CW::LuckyHitDamage, 0.5)],
    );
    s.mechanics
        .modifier_definitions
        .get_mut("luck")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.allies[0].stats.crit_rate = 0.0;
    if let Effect::Damage { hits, can_crit, .. } = &mut s.allies[0].actions[0].effects[0] {
        *hits = 2;
        *can_crit = true;
    }
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::Hit,
        uses: 1,
        effects: vec![buff],
        action: None,
        subject: None,
        expires_on: None,
        duration: 0,
    });
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(1)).hp,
        1000.0 - 100.0 - 250.0 - 200.0,
    );
}

#[test]
fn traditional_summon_reads_owners_current_bonuses() {
    let mut s = duel(CurrencyWarsPanel::default());
    let buff = war_buff(&mut s, "buff", &[(CW::DamageBonus, 0.5)]);
    s.allies[0].actions[0].effects = vec![buff];
    s.max_actions = 2;
    let mut strike = action("assist", vec![damage(100.0, Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "helper".into(),
        owner: UnitId(0),
        speed: 150.0,
        action: strike,
    });
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 850.0);
}

fn duel(panel: CurrencyWarsPanel) -> Scenario {
    let mut hero = unit(UnitId(0), 200.0);
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 100.0)]]);
    s.max_actions = 1;
    s.mechanics.currency_wars.push(panel);
    s
}

#[test]
fn zero_crit_rate_keeps_lucky_eligibility_per_hit() {
    let mut s = duel(CurrencyWarsPanel {
        lucky_hit_rate: 1.0,
        ..Default::default()
    });
    s.allies[0].stats.crit_rate = 0.0;
    let effects = &mut s.allies[0].actions[0].effects;
    if let Effect::Damage { can_crit, .. } = &mut effects[0] {
        *can_crit = true;
    }
    effects.push(damage(50.0, Target::AllEnemies));
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 750.0);
    s.mechanics.currency_wars.clear();
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 850.0);
}

#[test]
fn row_strength_and_eidolon_correction_use_separate_multipliers() {
    let mut s = duel(CurrencyWarsPanel {
        row: BattleRow::Back,
        back: Strength {
            base: 200.0,
            bonus: 0.30,
        },
        base_correction: 0.75,
        eidolons: 2,
        correction_per_eidolon: 0.05,
        damage_bonus: 0.20,
        lucky_hit_rate: 0.0,
        ..Default::default()
    });
    close(s.mechanics.currency_wars[0].strength(), 260.0);
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 422.8);
    s.mechanics.currency_wars[0].row = BattleRow::Front;
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 778.0);
}

#[test]
fn basic_and_independent_bonuses_stack_with_run_and_original_damage() {
    let mut s = duel(CurrencyWarsPanel {
        basic_bonus: 0.25,
        independent_multiplier: 2.0,
        lucky_hit_rate: 0.0,
        ..Default::default()
    });
    s.allies[0].stats.damage_bonus = 0.2;
    s.mechanics.ally_damage_factor = 0.5;
    s.mechanics.ally_damage_percent.push(DamagePercent {
        dealt: 110,
        taken: 100,
    });
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 835.0);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    close(state(&simulate(&s, 9).unwrap(), UnitId(1)).hp, 868.0);
}

#[test]
fn reductions_multiply_before_shield_and_the_panel_shows_the_total() {
    let panel = CurrencyWarsPanel {
        reductions: vec![0.2, 0.2],
        ..Default::default()
    };
    close(panel.damage_reduction(), 0.36);
    let mut s = duel(panel);
    s.waves[0][0].stats.speed = 300.0;
    s.waves[0][0].actions = vec![action("strike", vec![damage(100.0, Target::AllEnemies)])];
    s.mechanics.opening_ally_shield_percent = vec![5];
    let result = simulate(&s, 3).unwrap();
    let hero = state(&result, UnitId(0));
    close(hero.damage_reduction, 0.36);
    close(hero.shield, 0.0);
    close(hero.hp, 986.0);
    s.allies[0].stats.damage_reduction = 0.5;
    let result = simulate(&s, 3).unwrap();
    let hero = state(&result, UnitId(0));
    close(hero.damage_reduction, 0.68);
    close(hero.shield, 18.0);
    close(hero.hp, 1000.0);
}

#[test]
fn a_basic_attack_listener_does_not_inherit_the_basic_bonus() {
    let mut s = duel(CurrencyWarsPanel {
        basic_bonus: 1.0,
        lucky_hit_rate: 0.0,
        ..Default::default()
    });
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::Hit,
        uses: 1,
        effects: vec![damage(100.0, Target::AllEnemies)],
        action: None,
        subject: None,
        expires_on: None,
        duration: 0,
    });
    close(state(&simulate(&s, 0).unwrap(), UnitId(1)).hp, 700.0);
}

#[test]
fn panel_errors_are_caught_at_battle_start() {
    let mut s = duel(CurrencyWarsPanel::default());
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    assert_eq!(
        simulate(&s, 0).unwrap_err(),
        "currency_wars must be empty or match allies"
    );
    s.mechanics.currency_wars.pop();
    s.mechanics.currency_wars[0].reductions.push(1.1);
    assert!(simulate(&s, 0).unwrap_err().contains("currency_wars"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn lucky_hit_does_not_shift_the_critical_stream() {
    let mut s = duel(CurrencyWarsPanel {
        lucky_hit_rate: 0.5,
        ..Default::default()
    });
    s.allies[0].stats.crit_rate = 0.5;
    if let Effect::Damage { can_crit, .. } = &mut s.allies[0].actions[0].effects[0] {
        *can_crit = true;
    }
    let mut plain = s.clone();
    plain.mechanics.currency_wars.clear();
    let mut outcomes = [false; 4];
    for seed in 0..64 {
        let old = battle_core::diagnostics::simulate(&plain, seed, true).unwrap();
        let new = battle_core::diagnostics::simulate(&s, seed, true).unwrap();
        let hit = new.events.iter().find(|e| e.kind == "damage").unwrap();
        assert_eq!(
            hit.critical,
            old.events
                .iter()
                .find(|e| e.kind == "damage")
                .unwrap()
                .critical
        );
        let lucky = new.events.iter().any(|e| e.kind == "lucky_hit");
        let idx = 2 * usize::from(hit.critical.unwrap()) + usize::from(lucky);
        outcomes[idx] = true;
        close(hit.amount.unwrap(), [100.0, 200.0, 200.0, 400.0][idx]);
    }
    assert_eq!(outcomes, [true; 4]);
}

#[cfg(feature = "diagnostics")]
#[test]
fn shared_damage_skips_an_enemy_already_at_zero_in_the_same_batch() {
    use crate::common::{action, damage, damage_mark, unit};
    use battle_core::model::{ActionKind, BattleRow, Effect, Target};
    let mut s = super::quantum_scene(vec![(unit(UnitId(0), 100.), BattleRow::Front)], 2);
    s.mechanics.currency_wars.clear();
    let mut link = damage_mark(&mut s, "link", 0.);
    let Effect::AddModifier { target, .. } = &mut link else {
        unreachable!()
    };
    *target = Target::AllEnemies;
    s.mechanics.team_damage_shares.insert("link".into(), None);
    s.allies[0].actions = vec![action("both", vec![link, damage(100., Target::AllEnemies)])];
    for (hp, expected) in [(1000., 2), (1., 1)] {
        s.waves[0][0].initial_hp = hp;
        let r = super::play(&s, &[(0, ActionKind::Basic, None)]);
        let hits = |id: UnitId| {
            r.events
                .iter()
                .filter(|e| e.kind == "damage" && e.target == Some(id.into()))
                .count()
        };
        assert_eq!(hits(UnitId(1)), expected);
        assert_eq!(hits(UnitId(2)), 2);
    }
}
