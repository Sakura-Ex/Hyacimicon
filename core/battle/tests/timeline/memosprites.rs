mod currency_wars;
mod elements;
mod inheritance;
mod joint_attack;
mod linked_hits;
mod links;
mod retirement;
mod status_links;

use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression,
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn summon() -> Effect {
    Effect::SummonMemosprite {
        id: "sprite".into(),
    }
}

fn scene() -> Scenario {
    let mut owner = unit("owner", 100.);
    owner.actions = vec![action("call", vec![summon(), summon()])];
    let mut sprite = unit("sprite", 200.);
    sprite.stats.max_hp = 100.;
    sprite.initial_hp = 100.;
    sprite.actions = vec![action("strike", vec![damage(20., Target::AllEnemies)])];
    let mut s = scenario(vec![owner], vec![vec![unit("enemy", 1.)]]);
    s.max_av = 175.;
    s.mechanics.memosprites.push(Memosprite {
        owner: "owner".into(),
        unit: sprite,
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s
}

#[test]
fn independent_axis_health_and_mode_panel() {
    let mut s = scene();
    s.mechanics.currency_wars = vec![CurrencyWarsPanel::default()];
    s.mechanics.memosprites[0].currency_wars = Some(CurrencyWarsPanel {
        damage_bonus: 0.5,
        reductions: vec![0.25],
        ..Default::default()
    });
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(40., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    // 100 入场，125 受击，150 首次行动。
    assert_eq!(r.units.len(), 3);
    close(state(&r, "owner").hp, 960.);
    close(state(&r, "sprite").hp, 70.);
    close(state(&r, "sprite").damage_reduction, 0.25);
    close(state(&r, "enemy").hp, 970.);
}

#[test]
fn self_dismissal_frees_slot_and_recast_starts_fresh() {
    let mut s = scene();
    s.max_av = 275.;
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    for u in &r.units[2..] {
        assert!(!u.alive);
        close(u.accumulated_hp_loss, 0.);
    }
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn lethal_hit_releases_slot_only_after_revival_is_exhausted() {
    let mut s = scene();
    s.max_av = 225.;
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(120., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    assert!(!r.units[2].alive);
    close(r.units[3].hp, 100.);
    close(state(&r, "enemy").hp, 1000.);
    s.mechanics.memosprites[0].unit.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 3);
    close(r.units[2].hp, 50.);
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn owner_death_policy_is_explicit() {
    let mut s = scene();
    s.allies[0].initial_hp = 10.;
    s.allies.push(unit("other", 1.));
    s.mechanics.memosprites[0].position = BattlePosition::Support;
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(20., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "sprite").alive);
    s.mechanics.memosprites[0].dismiss_on_owner_death = false;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "sprite").hp, 100.);
    close(state(&r, "enemy").hp, 980.);
}

#[test]
fn sprite_can_bind_friendly_target_and_owner_can_recall_before_turn() {
    let mut s = scene();
    s.allies[0].initial_hp = 500.;
    s.mechanics
        .ally_target_actions
        .insert("sprite".into(), ["aid".into()].into());
    s.mechanics.memosprites[0].unit.actions = vec![action(
        "aid",
        vec![Effect::Energy {
            amount: 10.,
            target: Target::AbilityTarget,
        }],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").energy, 10.);
    s.allies[0].actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").energy, 0.);
    assert!(!state(&r, "sprite").alive);
}

#[test]
fn reentry_registers_a_fresh_ultimate_candidate() {
    let mut s = scene();
    s.max_av = 215.;
    let u = &mut s.mechanics.memosprites[0].unit;
    u.initial_energy = 100.;
    u.actions[0].kind = ActionKind::Ultimate;
    u.actions[0].energy_cost = 100.;
    u.actions[0].effects.push(Effect::DismissMemosprite {
        id: "sprite".into(),
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn stepped_reentry_after_hidden_event_and_queue_refill_keeps_public_indices() {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    let mut s = scene();
    s.max_av = 275.;
    s.waves[0][0].initial_hp = 20.;
    s.waves[0].push(unit("reserve", 1.));
    s.mechanics.queue_capacity = Some(1);
    let mut opening = action("start", vec![damage(1., Target::AllEnemies)]);
    opening.kind = ActionKind::FollowUp;
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "hidden".into(),
        stats: unit("event", 1.).stats,
        action: opening,
    });
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let mut turns = vec![];
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        if d.point == DecisionPoint::NormalTurn {
            let i = d.legal[0].actor;
            turns.push(i);
            let id = &d.observation.units[i].id;
            assert_eq!(id, if i == 0 { "owner" } else { "sprite" });
            assert_eq!(
                d.observation
                    .axis
                    .iter()
                    .filter(|a| a.id == "sprite")
                    .count(),
                usize::from(i != 0)
            );
        }
        let (id, choice) = (d.id, d.legal.first().cloned());
        battle.submit(id, choice).unwrap();
    }
    assert_eq!(turns, [0, 2, 0, 4]);
    close(state(&battle.into_result().unwrap(), "reserve").hp, 980.);
}

#[test]
fn wave_change_preserves_sprite_axis() {
    let mut s = scene();
    s.max_av = 225.;
    s.waves[0][0].initial_hp = 10.;
    s.waves.push(vec![unit("next", 1.)]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    close(state(&r, "next").hp, 980.);
}

#[test]
fn reject_conflicting_slot_future_enemy_id_and_wrong_caster() {
    let mut s = scene();
    s.mechanics.memosprites[0].position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    };
    assert!(simulate(&s, 42).unwrap_err().contains("position"));
    let mut s = scene();
    s.waves.push(vec![unit("sprite", 1.)]);
    assert!(simulate(&s, 42).unwrap_err().contains("duplicate"));
    let mut s = scene();
    s.waves[0][0].stats.speed = 110.;
    s.waves[0][0].actions = vec![action("wrong", vec![summon()])];
    assert!(simulate(&s, 42).unwrap_err().contains("invalid owner"));
}

// 以下比例和面板均为手算测试值。
fn inheritance(stat: InheritedStat, mode: InheritanceMode) -> MemospriteInheritance {
    MemospriteInheritance {
        stat,
        mode,
        ratio: 0.5,
    }
}

fn stat_bonus(s: &mut Scenario, id: &str, property: Property, value: f64) -> Effect {
    stat_modifier(
        s,
        id,
        property,
        Expression::Constant { value },
        Target::SelfUnit,
    )
}

fn stat_modifier(
    s: &mut Scenario,
    id: &str,
    property: Property,
    value: Expression,
    target: Target,
) -> Effect {
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 2,
            lifetime: None,
            properties: vec![PropertyChange { property, value }],
        },
    );
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: Expression::Constant { value: 1. },
    }
}

fn strike(scale: Scale) -> Effect {
    Effect::Damage {
        scale,
        ratio: 1.,
        flat: 0.,
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn dynamic_attack_matches_damage_expression_and_target_order() {
    let mut s = scene();
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        vec![inheritance(InheritedStat::Attack, InheritanceMode::Dynamic)],
    );
    s.allies[0].stats.attack = 30.;
    let attack = Property::Bonus(Attribute::Attack);
    let owner_bonus = stat_bonus(&mut s, "owner_buff", attack, 20.);
    let sprite_bonus = stat_bonus(&mut s, "sprite_buff", attack, 8.);
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![
        sprite_bonus,
        strike(Scale::Attack),
        Effect::SetDynamicValue {
            key: "attack".into(),
            target: Target::SelfUnit,
            value: Expression::Attribute {
                stat: Attribute::Attack,
                read: Read::Total,
            },
        },
        Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::HighestAttack,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::ContextTarget,
            }],
        },
    ];

    // 主人攻击 50 或 30，忆灵攻击为 10 + 8 + 主人攻击的一半。
    for (remove, expected, strongest) in [(false, 43., "owner"), (true, 33., "sprite")] {
        let effects = &mut s.allies[0].actions[0].effects;
        *effects = if remove {
            vec![
                owner_bonus.clone(),
                summon(),
                Effect::RemoveModifier {
                    id: "owner_buff".into(),
                    target: Target::SelfUnit,
                    from_any_source: true,
                },
            ]
        } else {
            vec![summon(), owner_bonus.clone()]
        };
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "enemy").hp, 1000. - expected);
        close(
            state(&r, "sprite").dynamic_values[&"attack".into()],
            expected,
        );
        close(state(&r, strongest).energy, 1.);
    }
}

#[test]
fn defense_snapshot_refreshes_only_on_new_entry_while_attack_tracks_owner() {
    let mut s = scene();
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        vec![
            inheritance(InheritedStat::Defense, InheritanceMode::Snapshot),
            inheritance(InheritedStat::Attack, InheritanceMode::Dynamic),
        ],
    );
    s.allies[0].stats.defense = 40.;
    s.mechanics.base_defense.insert("owner".into(), 20.);
    let defense = stat_bonus(&mut s, "guard", Property::DefenseAddedRatio, 0.5);
    let attack = stat_bonus(&mut s, "power", Property::Bonus(Attribute::Attack), 6.);
    s.allies[0].actions[0].effects = vec![summon(), defense, attack, summon()];
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.defense = 5.;
    sprite.actions[0].effects = vec![
        strike(Scale::Defense),
        strike(Scale::Attack),
        Effect::DismissMemosprite {
            id: "sprite".into(),
        },
    ];
    // 先取防御快照，再叠加主人增益。在场时重复召唤保留本次快照。
    let first = simulate(&s, 42).unwrap();
    close(state(&first, "enemy").hp, 1000. - 25. - 18.);
    s.max_av = 275.;
    let both = simulate(&s, 42).unwrap();
    close(state(&both, "enemy").hp, 1000. - 25. - 18. - 30. - 21.);
}

#[test]
fn reject_invalid_inheritance_recipient_duplicate_stat_and_bad_ratios() {
    let rule = || inheritance(InheritedStat::Attack, InheritanceMode::Dynamic);
    let mut negative = rule();
    negative.ratio = -0.5;
    let mut nonfinite = rule();
    nonfinite.ratio = f64::NAN;
    for (id, rules, reason) in [
        ("owner", vec![rule()], "unknown memosprite"),
        (
            "sprite",
            vec![
                rule(),
                inheritance(InheritedStat::Attack, InheritanceMode::Snapshot),
            ],
            "duplicate inheritance",
        ),
        ("sprite", vec![negative], "invalid inheritance ratio"),
        ("sprite", vec![nonfinite], "invalid inheritance ratio"),
    ] {
        let mut s = scene();
        s.mechanics.memosprite_inheritance.insert(id.into(), rules);
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn dynamic_defense_uses_each_units_own_base_defense() {
    let mut s = scene();
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        vec![inheritance(
            InheritedStat::Defense,
            InheritanceMode::Dynamic,
        )],
    );
    s.allies[0].stats.defense = 40.;
    s.mechanics.base_defense.insert("owner".into(), 20.);
    s.mechanics.base_defense.insert("sprite".into(), 8.);
    let guard = stat_bonus(&mut s, "guard", Property::DefenseAddedRatio, 0.5);
    s.allies[0].actions[0].effects = vec![summon(), guard.clone()];
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.defense = 12.;
    sprite.actions[0].effects = vec![
        guard,
        Effect::SetDynamicValue {
            key: "defense".into(),
            target: Target::SelfUnit,
            value: Expression::attribute(Attribute::Defense),
        },
        strike(Scale::Defense),
    ];
    // 主人防御 40 + 20 × 0.5，忆灵防御 12 + 8 × 0.5 + 50 × 0.5。
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "sprite").dynamic_values[&"defense".into()], 41.);
    close(state(&r, "enemy").hp, 959.);
}

#[test]
fn dynamic_attack_rejects_conversion_from_sprite_back_to_owner() {
    let mut s = scene();
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        vec![inheritance(InheritedStat::Attack, InheritanceMode::Dynamic)],
    );
    s.allies[0].initial_hp = 500.;
    let transfer = stat_modifier(
        &mut s,
        "transfer",
        Property::conversion(Attribute::Attack),
        Expression::attribute(Attribute::Attack),
        Target::AllyLowestHp,
    );
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![transfer, strike(Scale::Attack)];
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("cyclic attribute conversion"), "{error}");
}

#[test]
fn partial_entry_and_direct_supply_skip_healing_bonuses_and_heal_listeners() {
    for (points, expected) in [(0., 50.), (10., 60.), (90., 100.)] {
        let mut s = scene();
        s.max_actions = 1;
        s.mechanics.supply_only_memosprites.insert("sprite".into());
        s.allies[0].stats.healing_bonus = 1.;
        s.mechanics.memosprites[0].unit.stats.incoming_healing_bonus = 1.;
        s.allies[0].actions = vec![action(
            "call",
            vec![
                Effect::SummonMemospriteAtHp {
                    id: "sprite".into(),
                    fraction: 0.5,
                },
                Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.,
                    flat: 25.,
                    target: Target::OwnedMemosprite,
                },
                Effect::SupplyMemospriteHp {
                    amount: Expression::Constant { value: points },
                    target: Target::OwnedMemosprite,
                },
            ],
        )];
        for (event, amount) in [(BattleEvent::HpChanged, 1.), (BattleEvent::Heal, 10.)] {
            let mut t = Trigger::new(
                "owner",
                event,
                vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            );
            t.subject = Some("sprite".into());
            s.mechanics.triggers.push(t);
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "sprite").hp, expected);
        close(state(&r, "owner").energy, if points > 0. { 1. } else { 0. });
    }
}

#[test]
fn invalid_entry_and_foreign_supply_rules_are_rejected() {
    for fraction in [0., -1., 1.01, f64::NAN] {
        let mut s = scene();
        s.allies[0].actions = vec![action(
            "call",
            vec![Effect::SummonMemospriteAtHp {
                id: "sprite".into(),
                fraction,
            }],
        )];
        assert!(simulate(&s, 42).is_err());
    }
    let mut s = scene();
    s.mechanics.supply_only_memosprites.insert("owner".into());
    assert!(simulate(&s, 42).is_err());
}

#[test]
fn guard_spends_five_times_only_the_part_below_one_hp() {
    for (hit, expected_hp, expected_guard) in [(998., 2., 100.), (1000., 1., 95.), (1009., 1., 50.)]
    {
        let mut s = scene();
        s.mechanics
            .memosprite_lethal_guards
            .insert("sprite".into(), 5.);
        let foe = &mut s.waves[0][0];
        foe.stats.speed = 80.;
        foe.actions = vec![action("snipe", vec![damage(hit, Target::EnemyLowestHp)])];
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "owner").hp, expected_hp);
        close(state(&r, "sprite").hp, expected_guard);
    }
}
