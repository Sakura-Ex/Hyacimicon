//! 货币战争面板与基础伤害、暴击、护盾和随机流的组合。
use crate::common;
use battle_core::{engine::simulate, model::*};
use common::*;

fn duel(panel: CurrencyWarsPanel) -> Scenario {
    let mut hero = unit("hero", 200.0);
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![unit("enemy", 100.0)]]);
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
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 750.0);
    s.mechanics.currency_wars.clear();
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 850.0);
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
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 422.8);
    s.mechanics.currency_wars[0].row = BattleRow::Front;
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 778.0);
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
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 835.0);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    close(state(&simulate(&s, 9).unwrap(), "enemy").hp, 868.0);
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
    let hero = state(&result, "hero");
    close(hero.damage_reduction, 0.36);
    close(hero.shield, 0.0);
    close(hero.hp, 986.0);
    s.allies[0].stats.damage_reduction = 0.5;
    let result = simulate(&s, 3).unwrap();
    let hero = state(&result, "hero");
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
        owner: "hero".into(),
        event: BattleEvent::Hit,
        uses: 1,
        effects: vec![damage(100.0, Target::AllEnemies)],
        action: None,
        subject: None,
        expires_on: None,
        duration: 0,
    });
    close(state(&simulate(&s, 0).unwrap(), "enemy").hp, 700.0);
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
