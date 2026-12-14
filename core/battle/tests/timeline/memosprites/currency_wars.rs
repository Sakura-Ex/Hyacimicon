use super::*;
use battle_core::modifiers::CurrencyWarsProperty as CW;
use InheritanceMode::{Dynamic, Snapshot};
use InheritedCurrencyWarsStat as Stat;

fn with_panel(mode: InheritanceMode, stats: &[Stat]) -> Scenario {
    let mut s = scene();
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.memosprites[0].currency_wars = Some(CurrencyWarsPanel::default());
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        stats
            .iter()
            .map(|&stat| inheritance(InheritedStat::CurrencyWars(stat), mode))
            .collect(),
    );
    s
}

#[test]
fn strength_tracks_owner_speed_and_sprite_bonuses_preserve_snapshot() {
    for (mode, expected) in [(Snapshot, 64.), (Dynamic, 84.)] {
        let mut s = with_panel(mode, &[Stat::FrontStrengthBonus]);
        let strength = stat_bonus(
            &mut s,
            "steps",
            Property::CurrencyWars(CW::FrontStrengthPerTenSpeed),
            0.1,
        );
        let speed = stat_bonus(&mut s, "haste", Property::Bonus(Attribute::Speed), 100.);
        let own = stat_bonus(
            &mut s,
            "own",
            Property::CurrencyWars(CW::FrontStrengthBonus),
            0.2,
        );
        s.allies[0].actions[0].effects = vec![strength, summon(), speed];
        let sprite = &mut s.mechanics.memosprites[0].unit;
        sprite.stats.speed = 250.;
        sprite.actions[0]
            .effects
            .extend([own, damage(20., Target::AllEnemies)]);
        // 主人从 10 档升至 20 档，继承一半，忆灵第二次命中另有 20%。
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "enemy").hp, 1000. - expected);
    }
}

#[test]
fn correction_strength_independent_bonus_and_reduction_keep_their_own_factors() {
    let mut s = with_panel(
        Dynamic,
        &[
            Stat::FrontStrengthBase,
            Stat::Correction,
            Stat::IndependentBonus,
            Stat::DamageReduction,
        ],
    );
    let owner = &mut s.mechanics.currency_wars[0];
    owner.base_correction = 0.2;
    owner.eidolons = 2;
    owner.correction_per_eidolon = 0.1;
    owner.independent_multiplier = 1.5;
    owner.reductions = vec![0.2, 0.5];
    let sprite = s.mechanics.memosprites[0].currency_wars.as_mut().unwrap();
    sprite.independent_multiplier = 2.;
    sprite.reductions = vec![0.25];
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(40., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    // 20 × 1.5 强度 × 1.2 补正 × 2 自身独立倍率 × 1.25 继承独立倍率。
    close(state(&r, "enemy").hp, 910.);
    // 40 × 0.75 × (1 - 0.6 × 0.5)。
    close(state(&r, "sprite").hp, 79.);
    close(state(&r, "sprite").damage_reduction, 0.475);
}

#[test]
fn currency_wars_inheritance_requires_explicit_panels() {
    let mut s = with_panel(Snapshot, &[Stat::BasicBonus]);
    s.mechanics.memosprites[0].currency_wars = None;
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("memosprite currency_wars panel"));
    s.mechanics.currency_wars.clear();
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requires currency_wars panels"));
}
