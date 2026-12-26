//! 继承比例、面板与技能均为便于手算的合成样例。
use super::*;
use InheritanceMode::{Dynamic, Snapshot};
use InheritedStat::*;

fn inherit(s: &mut Scenario, mode: InheritanceMode, stats: &[InheritedStat]) {
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        stats.iter().map(|&stat| inheritance(stat, mode)).collect(),
    );
}

#[test]
fn unused_sprite_actions_must_have_valid_energy_costs() {
    let mut s = scene();
    s.allies[0].actions = vec![idle()];
    s.mechanics.memosprites[0].unit.actions[0].energy_cost = -1.;
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("energy_cost") && error.contains("sprite"));
}

#[test]
fn energy_inheritance_changes_the_cap_and_preserves_initial_points() {
    for mode in [Snapshot, Dynamic] {
        let mut s = scene();
        inherit(&mut s, mode, &[MaxEnergy]);
        s.mechanics.memosprites[0].unit.initial_energy = 125.;
        s.max_actions = 1;
        close(state(&simulate(&s, 42).unwrap(), "sprite").energy, 125.);
        s.allies[0].actions[0].effects.push(Effect::Energy {
            amount: 200.,
            target: Target::AllAllies,
        });
        close(state(&simulate(&s, 42).unwrap(), "sprite").energy, 150.);

        s.allies[0].max_energy = f64::MAX;
        s.mechanics.memosprites[0].unit.max_energy = f64::MAX;
        assert!(simulate(&s, 42)
            .unwrap_err()
            .contains("invalid memosprite resources"));
    }
}

#[test]
fn dynamic_health_and_speed_refresh_on_gain_and_removal_mid_wait() {
    let mut s = scene();
    inherit(&mut s, Dynamic, &[MaxHp, Speed]);
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.initial_hp = 75.;
    sprite.stats.speed = 100.;
    let hp = stat_bonus(&mut s, "hp", Property::MaxHpFlat, 400.);
    let speed = stat_bonus(&mut s, "speed", Property::Bonus(Attribute::Speed), 100.);
    s.allies[0].actions[0].effects = vec![summon(), hp, speed];
    s.max_actions = 1;
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, "sprite");
    // 入场生命 600 × 75%，随后上限升至 800，当前生命保持不变。
    close(sprite.hp, 450.);
    close(sprite.max_hp, 800.);
    close(sprite.speed, 200.);

    s.allies[0].actions[0].effects.push(Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 400.,
        target: Target::AllAllies,
    });
    s.max_actions = 2;
    s.mechanics.cycles = vec![120., 55.];
    s.mechanics.triggers.push(Trigger {
        owner: "owner".into(),
        event: BattleEvent::CycleEnd,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: ["hp", "speed"]
            .map(|id| Effect::RemoveModifier {
                id: id.into(),
                target: Target::SelfUnit,
                from_any_source: true,
            })
            .into(),
    });
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, "sprite");
    close(sprite.speed, 150.);
    close(sprite.max_hp, 600.);
    close(sprite.recoverable_hp_cap, 600.);
    close(sprite.hp, 600.);
    close(sprite.accumulated_hp_loss, 0.);
    // AV 100 入场，120 时已走 4000，剩余 6000 以速度 150 走完。
    close(r.elapsed_av, 160.);
    close(state(&r, "enemy").hp, 980.);
}

#[test]
fn snapshot_reentry_uses_new_health_and_speed_without_reusing_old_distance() {
    let mut s = scene();
    inherit(&mut s, Snapshot, &[MaxHp, Speed]);
    s.mechanics.memosprites[0].unit.initial_hp = 50.;
    let hp = stat_bonus(&mut s, "hp", Property::MaxHpFlat, 200.);
    let speed = stat_bonus(&mut s, "speed", Property::Bonus(Attribute::Speed), 25.);
    s.allies[0].actions[0].effects = vec![summon(), hp, speed];
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    s.max_av = 210.;
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let old = &r.units[2];
    let new = &r.units[3];
    assert!(!old.alive && new.alive);
    close(old.max_hp, 600.);
    close(new.max_hp, 700.);
    close(new.hp, 350.);
    close(new.speed, 262.5);
    close(new.remaining_distance, 10000.);
}

#[test]
fn owners_and_ratios_are_bound_per_sprite() {
    let mut s = scene();
    s.mechanics.memosprites[0].position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 2,
    };
    let mut other = unit("other", 80.);
    other.stats.max_hp = 1600.;
    other.actions = vec![action(
        "call",
        vec![Effect::SummonMemosprite {
            id: "second".into(),
        }],
    )];
    s.allies.push(other);
    let mut second = s.mechanics.memosprites[0].clone();
    second.owner = "other".into();
    second.unit.id = "second".into();
    second.position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 3,
    };
    s.mechanics.memosprites.push(second);
    inherit(&mut s, Dynamic, &[MaxHp]);
    s.mechanics.memosprite_inheritance.insert(
        "second".into(),
        vec![MemospriteInheritance {
            stat: MaxHp,
            mode: Dynamic,
            ratio: 0.25,
        }],
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "sprite").max_hp, 600.);
    close(state(&r, "second").max_hp, 500.);
}

#[test]
fn inherited_offense_applies_to_critical_hits_and_only_counts_excess_multiplier() {
    let mut s = scene();
    inherit(
        &mut s,
        Snapshot,
        &[
            CritRate,
            CritDamage,
            DamageBonus,
            DefenseReduction,
            DefenseIgnore,
            ResistancePenetration,
            IndependentMultiplier,
        ],
    );
    s.mechanics
        .memosprite_inheritance
        .get_mut("sprite")
        .unwrap()[0]
        .ratio = 1.;
    let owner = &mut s.allies[0].stats;
    owner.crit_rate = 1.;
    owner.crit_damage = 0.5;
    owner.damage_bonus = 0.4;
    owner.defense_reduction = 0.6;
    owner.defense_ignore = 0.4;
    owner.resistance_penetration = 0.2;
    owner.independent_multiplier = 1.5;
    s.waves[0][0].stats.defense = 420.;
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.independent_multiplier = 1.25;
    sprite.actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 100.,
        hits: 1,
        can_crit: true,
        target: Target::AllEnemies,
    }];
    let r = simulate(&s, 42).unwrap();
    // 100 × 增伤 1.2 × 独立倍率 1.5 × 防御 0.5 × 抗性 1.1 × 暴击 2.25。
    close(state(&r, "enemy").hp, 1000. - 222.75);
}

#[test]
fn taunt_changes_target_and_inherited_mitigation_applies_to_incoming_damage() {
    let mut s = scene();
    s.mechanics.memosprites[0].unit.stats.taunt = 0.25;
    let owner = &mut s.allies[0].stats;
    owner.resistance = 0.4;
    owner.vulnerability = 0.2;
    owner.damage_reduction = 0.5;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.;
    enemy.actions = vec![action("hit", vec![damage(80., Target::EnemyRandomTaunt)])];
    // 同一随机数约为 0.61，主人被选中的概率从 1/1.25 下降到 1/1.75。
    let before = simulate(&s, 42).unwrap();
    close(state(&before, "sprite").hp, 100.);
    inherit(
        &mut s,
        Dynamic,
        &[Taunt, Resistance, Vulnerability, DamageReduction],
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").hp, 1000.);
    close(state(&r, "sprite").damage_reduction, 0.25);
    close(state(&r, "sprite").hp, 100. - 80. * 0.8 * 1.1 * 0.75);
}

#[test]
fn support_effects_use_inherited_bonuses_and_only_excess_energy_rate() {
    let mut s = scene();
    inherit(
        &mut s,
        Dynamic,
        &[
            HealingBonus,
            IncomingHealingBonus,
            ShieldBonus,
            EnergyRegenRate,
            BreakEffect,
        ],
    );
    let owner = &mut s.allies[0].stats;
    owner.healing_bonus = 0.4;
    owner.incoming_healing_bonus = 0.2;
    owner.shield_bonus = 0.5;
    let regen = stat_bonus(
        &mut s,
        "regen",
        Property::Bonus(Attribute::EnergyRegenRate),
        0.4,
    );
    let boost = stat_bonus(
        &mut s,
        "break",
        Property::Bonus(Attribute::BreakEffect),
        0.6,
    );
    s.allies[0].actions[0].effects = vec![summon(), regen, boost];
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.initial_hp = 10.;
    sprite.actions[0].energy_gain = 20.;
    sprite.actions[0].effects = vec![
        Effect::Heal {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 50.,
            target: Target::SelfUnit,
        },
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 20.,
            max_total: 100.,
            duration_turns: 2,
            target: Target::SelfUnit,
        },
        Effect::SetDynamicValue {
            key: "break".into(),
            target: Target::SelfUnit,
            value: Expression::attribute(Attribute::BreakEffect),
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, "sprite");
    close(sprite.hp, 75.);
    close(sprite.shield, 25.);
    close(sprite.energy, 24.);
    close(sprite.dynamic_values[&"break".into()], 0.3);
}

#[test]
fn status_and_break_modifiers_contribute_to_inherited_attributes() {
    use Attribute as A;
    use Property as P;
    for (stat, property, attribute) in [
        (EffectHit, P::EffectHit, A::EffectHit),
        (EffectRes, P::EffectRes, A::EffectRes),
        (ControlRes, P::ControlRes, A::ControlRes),
        (BreakEfficiency, P::BreakEfficiency, A::BreakEfficiency),
        (SuperBreakBonus, P::SuperBreakBonus, A::SuperBreakBonus),
        (
            BreakVulnerability,
            P::BreakVulnerability,
            A::BreakVulnerability,
        ),
    ] {
        for (mode, expected) in [(Snapshot, 0.1), (Dynamic, 0.2)] {
            let mut s = scene();
            inherit(&mut s, mode, &[stat]);
            let effect = stat_bonus(&mut s, "boost", property, 0.2);
            s.allies[0].actions[0].effects = vec![effect.clone(), summon(), effect];
            s.mechanics.memosprites[0].unit.actions[0].effects = vec![Effect::SetDynamicValue {
                key: "value".into(),
                target: Target::SelfUnit,
                value: Expression::attribute(attribute),
            }];
            let r = simulate(&s, 42).unwrap();
            let actual = state(&r, "sprite").dynamic_values[&"value".into()];
            assert!(
                (actual - expected).abs() < 1e-9,
                "{stat:?} {mode:?}: {actual}"
            );
        }
    }
}

#[test]
fn inheritance_boundary_expiry_after_dismissal_preserves_last_hp_basis() {
    use battle_core::modifiers::{Lifetime, TickUnit};

    let mut s = scene();
    inherit(&mut s, Dynamic, &[MaxHp]);
    let growth = stat_bonus(&mut s, "growth", Property::MaxHpFlat, 400.);
    s.allies[0].actions[0].effects = vec![summon(), growth];
    let cost = stat_bonus(&mut s, "cost", Property::MaxHpFlat, -700.);
    let marker = stat_bonus(&mut s, "marker", Property::DamageBonus, 0.1);
    s.mechanics
        .modifier_definitions
        .get_mut("marker")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::ActionEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![
        cost,
        marker,
        Effect::DismissMemosprite {
            id: "sprite".into(),
        },
    ];
    // 入场上限 600，主人增益提供 200。退场后增伤到期应保留 800 - 700。
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, "sprite");
    assert!(!sprite.alive);
    close(sprite.max_hp, 100.);
}

#[test]
fn inheritance_boundary_rejects_damage_reduction_above_one_before_it_creates_shield() {
    let mut s = scene();
    inherit(&mut s, Dynamic, &[DamageReduction]);
    s.allies[0].stats.damage_reduction = 0.8;
    s.mechanics.memosprites[0].unit.stats.damage_reduction = 0.7;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.;
    enemy.actions = vec![action("hit", vec![damage(50., Target::AllEnemies)])];
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("damage reduction"), "{error}");
}
