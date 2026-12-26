//! 角色与小队词缀的安装、实例隔离和重复模拟。
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};

#[test]
fn light_cone_ids_preserve_raw_numbers_and_leave_zero_for_absence() {
    const UNKNOWN: Option<LightConeId> = LightConeId::new(u16::MAX);
    assert_eq!(size_of::<Option<LightConeId>>(), size_of::<u16>());
    assert_eq!(LightConeId::new(0), None);
    assert_eq!(UNKNOWN.unwrap().raw(), u16::MAX);
    assert_eq!(UNKNOWN.unwrap().rarity(), None);
    assert_eq!(LightConeId::A_GROUNDED_ASCENT.raw(), 23034);
    assert_eq!(LightConeId::THUS_BURNS_THE_DAWN.raw(), 23044);
    for (raw, rarity) in [(20000, 3), (21000, 4), (22000, 4), (23000, 5), (24000, 5)] {
        let id = LightConeId::new(raw).unwrap();
        assert_eq!(id.series(), raw / 1000);
        assert_eq!(id.rarity(), Some(rarity));
    }
}

#[test]
fn blade_recovery_is_local_and_resets_each_simulation() {
    let mut ally = unit("ally", 110.);
    ally.actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1. },
            minimum_hp: 1.,
            target: Target::AllAllies,
        }],
    )];
    let mut s = scenario(
        vec![unit("first", 100.), ally],
        vec![vec![unit("enemy", 1.)]],
    );
    s.max_actions = 1;
    let blade = {
        let mut b = super::build_at("first", 120502, Some(0.));
        b.stars = 3;
        b
    };
    s.install_lineup_with_fixed_allies(&[blade], TeamBuild::default())
        .unwrap();
    for _ in 0..2 {
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, "first");
        close(b.hp, 1000.);
        let buff = b
            .modifiers
            .iter()
            .find(|m| m.id == "cw/blade/first/damage")
            .unwrap();
        assert_eq!(buff.source, "first");
        close(b.dynamic_values[&"blade.extra_remaining".into()], 1.);
        let other = state(&r, "ally");
        close(other.hp, 1.);
        assert!(!other
            .dynamic_values
            .contains_key(&"blade.extra_remaining".into()));
        assert!(!other.modifiers.iter().any(|m| m.id == buff.id));
    }
}

#[test]
fn rejects_conflicts_before_mutating_the_scene() {
    let mut s = scenario(vec![unit("a", 100.0)], vec![vec![unit("enemy", 1.0)]]);
    assert!(s
        .install_lineup(
            &[{
                let mut b = CharacterBuild::new("unknown", 120502);
                b.stars = 2;
                b
            }],
            TeamBuild::default()
        )
        .is_err());
    s.allies[0].actions.push(action("blade.charged", vec![]));
    assert!(s
        .install_lineup(
            &[{
                let mut b = CharacterBuild::new("a", 120502);
                b.stars = 2;
                b
            }],
            TeamBuild::default()
        )
        .is_err());
    assert!(s.mechanics.triggers.is_empty());
    assert!(s.mechanics.modifier_definitions.is_empty());
    assert!(s.mechanics.dynamic_values.is_empty());
    assert!(s.mechanics.support_costs.is_empty());
    assert_eq!(s.allies[0].actions.len(), 2);
}

#[test]
fn team_wound_is_local_to_each_owner_and_installation_is_atomic() {
    let mut s = scenario(
        vec![unit("a", 100.0), unit("b", 90.0)],
        vec![vec![unit("enemy", 1.0)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.5 },
            minimum_hp: 0.0,
            target: Target::SelfUnit,
        }],
    )];
    let mut conflict = s.clone();
    conflict
        .mechanics
        .dynamic_values
        .entry("b".into())
        .or_default()
        .insert("permanent_wound.reduction".into(), 123.0);
    assert!(conflict.add_permanent_wound().is_err());
    assert!(conflict.mechanics.triggers.is_empty());
    assert!(conflict.mechanics.modifier_definitions.is_empty());
    close(
        conflict.mechanics.dynamic_values["b"][&"permanent_wound.reduction".into()],
        123.0,
    );
    assert!(!conflict.mechanics.dynamic_values.contains_key("a"));
    s.add_permanent_wound().unwrap();
    assert!(s.add_permanent_wound().is_err());
    for _ in 0..2 {
        let result = simulate(&s, 42).unwrap();
        close(state(&result, "a").max_hp, 1000.0);
        close(state(&result, "a").recoverable_hp_cap, 900.0);
        close(state(&result, "b").max_hp, 1000.0);
        close(
            state(&result, "b").dynamic_values[&"permanent_wound.reduction".into()],
            0.0,
        );
        assert!(!state(&result, "enemy")
            .dynamic_values
            .contains_key(&"permanent_wound.reduction".into()));
    }
}

#[test]
fn life_drain_refreshes_all_living_opponents_and_can_be_removed() {
    let mut s = scenario(
        vec![unit("a", 90.0), unit("b", 80.0)],
        vec![vec![unit("caster", 100.0)]],
    );
    let effect = s.register_life_drain().unwrap();
    assert!(s.register_life_drain().is_err());
    s.waves[0][0].actions = vec![action("202303005", vec![effect.clone(), effect])];
    s.allies[0].actions = vec![action(
        "cleanse",
        vec![Effect::RemoveModifier {
            id: "cw/status/life_drain".into(),
            from_any_source: true,
            target: Target::SelfUnit,
        }],
    )];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "caster").recoverable_hp_cap, 1000.0);
    close(state(&r, "a").recoverable_hp_cap, 1000.0);
    close(state(&r, "a").hp, 700.0);
    close(state(&r, "b").recoverable_hp_cap, 700.0);
    close(state(&r, "b").max_hp, 1000.0);
    close(state(&r, "b").accumulated_hp_loss, 0.0);
}

#[test]
fn blade_checks_stars_and_explicit_position_before_installing() {
    let mut s = scenario(vec![unit("a", 100.)], vec![vec![unit("e", 1.)]]);
    for stars in [0, 4] {
        assert!(s
            .install_lineup(
                &[{
                    let mut b = CharacterBuild::new("a", 120502);
                    b.stars = stars;
                    b
                }],
                TeamBuild::default()
            )
            .is_err());
    }
    s.mechanics.ally_positions.push(BattlePosition::Line {
        row: BattleRow::Back,
        slot: 0,
    });
    let mut back = s.clone();
    back.install_lineup(&[CharacterBuild::new("a", 120502)], TeamBuild::default())
        .unwrap();
    assert!(!back.mechanics.support_costs.contains_key("a"));
    s.mechanics.ally_positions[0] = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    };
    s.install_lineup(&[CharacterBuild::new("a", 120502)], TeamBuild::default())
        .unwrap();
    assert!(s
        .install_lineup(&[CharacterBuild::new("a", 120502)], TeamBuild::default())
        .is_err());
    for event in [BattleEvent::TurnStart, BattleEvent::HpLost] {
        assert!(s
            .mechanics
            .triggers
            .iter()
            .any(|t| t.event == event && t.subject.as_deref() == Some("a") && t.owner == "a"));
    }
    assert_eq!(s.mechanics.persistent_listeners.len(), 1);
    let watch = &s.mechanics.persistent_listeners[0];
    assert_eq!(watch.owner, "a");
    assert!(
        matches!(&watch.response,battle_core::model::PersistentResponse::FollowUp{action} if action=="blade.charged")
    );
    assert_eq!(s.allies[0].actions.len(), 5);
}

#[test]
fn invalid_recovery_reductions_leave_both_status_maps_unchanged() {
    use battle_core::expression::Expression;
    let mut s = scenario(vec![unit("a", 100.)], vec![vec![unit("e", 1.)]]);
    s.register_life_drain().unwrap();
    let id = "cw/status/life_drain";
    let rule = s.mechanics.status_rules[id];
    for value in [-0.1, 1.1, f64::NAN] {
        let mut def = s.mechanics.modifier_definitions[id].clone();
        def.properties[0].value = Expression::Constant { value };
        assert!(s
            .register_status("invalid", def, rule, Target::AllEnemies)
            .is_err());
        assert_eq!(s.mechanics.status_rules.len(), 1);
        assert_eq!(s.mechanics.modifier_definitions.len(), 1);
    }
}

#[test]
fn role_panels_overwrite_only_their_base_values_and_keep_equipment() {
    use BattleRow::{Back, Front};
    for (id, row, front, back, correction, per_rank) in [
        (151112, Front, 280., 23., 0., 0.),
        (141402, Back, 160., 320., 0.5, 0.),
        (121302, Front, 320., 23., 1.25, 0.1),
        (121802, Front, 240., 23., 1., 0.1),
        (122002, Front, 240., 23., 0.25, 0.),
        (132102, Front, 240., 240., 0.5, 0.),
        (132102, Back, 240., 240., 0.5, 0.),
        (131702, Front, 160., 240., 0.75, 0.05),
        (131702, Back, 160., 240., 0.75, 0.05),
        (120302, Front, 240., 240., 0.5, 0.),
        (120302, Back, 240., 240., 0.5, 0.),
    ] {
        let mut s = super::quantum_scene(
            vec![(unit("role", 100.), row), (unit("ally", 1.), Front)],
            1,
        );
        let p = &mut s.mechanics.currency_wars[0];
        p.front.base = 17.;
        p.back.base = 23.;
        p.front.bonus = 0.18;
        p.back.bonus = 0.28;
        p.base_correction = 1.25;
        p.correction_per_eidolon = 0.75;
        p.independent_multiplier = 1.25;
        for u in &s.allies {
            s.mechanics.base_attack.insert(u.id.clone(), u.stats.attack);
            s.mechanics.base_speed.insert(u.id.clone(), u.stats.speed);
        }
        let mut b = super::build_at("role", id, Some(0.));
        b.stars = 2;
        b.eidolons = 1;
        s.install_lineup_with_fixed_allies(&[b], super::elation_team(1.))
            .unwrap_or_else(|e| panic!("{id} {row:?}: {e}"));
        let panel = &s.mechanics.currency_wars[0];
        assert_eq!(
            (
                panel.front.base,
                panel.back.base,
                panel.base_correction,
                panel.correction_per_eidolon
            ),
            (front, back, correction, per_rank),
            "{id} {row:?}"
        );
        assert_eq!((panel.row, panel.eidolons), (row, 1));
        close(panel.front.bonus, 0.18);
        close(panel.back.bonus, 0.28);
        close(panel.independent_multiplier, 1.25);
    }
}

/// 同一个安装入口应同时保护定义表和状态规则。冲突后允许清除残留并重试。
fn check_modifier_conflicts(
    template: Scenario,
    keys: &[&str],
    install: impl Fn(&mut Scenario) -> Result<(), String>,
) {
    let mut clean = template.clone();
    install(&mut clean).unwrap();
    for &key in keys {
        assert!(
            clean.mechanics.modifier_definitions.contains_key(key),
            "{key}"
        );
        for only_status in [false, true] {
            let mut scene = template.clone();
            if only_status {
                scene.mechanics.status_rules.insert(
                    key.into(),
                    StatusRule {
                        kind: StatusKind::Debuff,
                        dispellable: true,
                        chance: None,
                    },
                );
            } else {
                let _ = damage_mark(&mut scene, key, 0.25);
            }
            let before = format!("{scene:?}");
            assert!(
                install(&mut scene).is_err(),
                "accepted {key}, status only = {only_status}"
            );
            assert_eq!(format!("{scene:?}"), before, "changed template for {key}");
            scene.mechanics.status_rules.remove(key);
            scene.mechanics.modifier_definitions.remove(key);
            install(&mut scene).unwrap();
            assert_eq!(format!("{scene:?}"), format!("{clean:?}"), "retry {key}");
        }
    }
}

#[test]
fn permanent_wound_checks_all_members_before_installing_the_first() {
    let s = scenario(
        vec![unit("a", 100.), unit("b", 90.)],
        vec![vec![unit("enemy", 1.)]],
    );
    check_modifier_conflicts(
        s,
        &["cw/permanent_wound/a/wound", "cw/permanent_wound/b/wound"],
        Scenario::add_permanent_wound,
    );
}

#[test]
fn speed_equipment_preserves_existing_rules_and_trigger_indices() {
    let mut s = scenario(vec![unit("hero", 135.)], vec![vec![unit("enemy", 1.)]]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.base_speed.insert("hero".into(), 100.);
    check_modifier_conflicts(s.clone(), &["cw/items-009/hero/0"], |s| {
        s.add_anti_gravity_boots("hero")
    });
    check_modifier_conflicts(s, &["cw/items-015/hero/0"], |s| {
        s.add_light_speed_propeller("hero")
    });
}

#[test]
fn jade_contract_checks_status_and_definition_before_writing() {
    let mut s = super::quantum_scene(
        vec![
            (unit("jade", 100.), BattleRow::Back),
            (unit("front", 1.), BattleRow::Front),
        ],
        1,
    );
    s.allies[0].actions.clear();
    s.allies[0].max_energy = 140.;
    check_modifier_conflicts(s, &["cw/jade/jade/collector"], |s| {
        s.install_lineup_with_fixed_allies(
            &[CharacterBuild::new("jade", 131402)],
            TeamBuild::default(),
        )
    });
}

#[test]
fn blade_front_requires_a_participating_front_slot() {
    for position in [BattlePosition::Support, BattlePosition::Beyond] {
        let mut s = scenario(vec![unit("blade", 100.)], vec![vec![unit("foe", 1.)]]);
        s.mechanics.ally_positions = vec![position];
        super::rejected_install(&mut s, |s| {
            s.install_lineup(
                &[CharacterBuild::new("blade", 120502)],
                TeamBuild::default(),
            )
        });
    }
}

#[test]
fn blade_front_checks_status_and_definition_before_writing() {
    let s = scenario(vec![unit("blade", 100.)], vec![vec![unit("enemy", 1.)]]);
    check_modifier_conflicts(s, &["cw/blade/blade/damage"], |s| {
        s.install_lineup(
            &[CharacterBuild::new("blade", 120502)],
            TeamBuild::default(),
        )
    });
}

#[test]
fn permansor_bond_rejects_existing_rules() {
    let s = super::quantum_scene(
        vec![
            (unit("front", 1.), BattleRow::Front),
            (unit("terra", 100.), BattleRow::Back),
        ],
        1,
    );
    let b = CharacterBuild::new("terra", 141402);
    check_modifier_conflicts(s, &["twin_dragons.comrade"], |s| {
        s.install_lineup_with_fixed_allies(std::slice::from_ref(&b), TeamBuild::default())
    });
}

#[test]
fn cyrene_and_phainon_reject_a_conflicting_blessing_in_both_orders() {
    for swap in [true, false] {
        let mut party = vec![
            (unit("cy", 100.), BattleRow::Front),
            (unit("ally", 1.), BattleRow::Front),
        ];
        if swap {
            party.reverse();
        }
        let s = super::elation_scene(party, 1, true);
        check_modifier_conflicts(s, &["phainon.burning"], |s| {
            s.install_lineup(
                &[
                    super::build_at("cy", 1415, None),
                    CharacterBuild::new("ally", 1408),
                ],
                TeamBuild::default(),
            )
        });
    }
}

#[test]
fn jiaoqiu_checks_the_roast_and_both_field_definitions() {
    let s = super::quantum_scene(vec![(unit("j", 100.), BattleRow::Front)], 1);
    check_modifier_conflicts(
        s,
        &["jiaoqiu/ashen_roast", "jiaoqiu/zone", "jiaoqiu/zone_enemy"],
        |s| {
            s.install_lineup(
                &[super::build_at("j", 121802, Some(0.))],
                TeamBuild::default(),
            )
        },
    );
}

#[test]
fn eidolons_only_claim_modifier_ids_when_unlocked() {
    use BattleRow::{Back, Front};
    for (id, row, rank, key) in [
        (130802, Front, 1, "acheron.passive"),
        (130802, Front, 4, "acheron.e4"),
        (141402, Back, 3, "permansor_terrae.rank3"),
        (141402, Back, 5, "permansor_terrae.rank5"),
        (141402, Back, 6, "permansor_terrae.vulnerability"),
    ] {
        let s = super::quantum_scene(
            vec![(unit("role", 100.), row), (unit("ally", 1.), Front)],
            1,
        );
        let install = |s: &mut Scenario, level| {
            let mut b = super::build_at("role", id, None);
            b.eidolons = level;
            s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        };
        let mut below = s.clone();
        let _ = damage_mark(&mut below, key, 0.25);
        let old = format!("{:?}", below.mechanics.modifier_definitions[key]);
        install(&mut below, rank - 1).unwrap();
        assert_eq!(
            format!("{:?}", below.mechanics.modifier_definitions[key]),
            old,
            "{key}"
        );
        assert!(!below.mechanics.status_rules.contains_key(key));
        check_modifier_conflicts(s, &[key], |scene| install(scene, rank));
    }
}

#[test]
fn explicit_performer_survives_both_field_orders_and_rejects_a_conflicting_skill() {
    use BattleRow::Front;
    for aha_first in [true, false] {
        for reverse_builds in [true, false] {
            let mut party = vec![(unit("wolf", 100.), Front), (unit("aha", 90.), Front)];
            if aha_first {
                party.reverse();
            }
            let mut s = super::elation_scene(party, 2, false);
            let mut builds = [
                super::elation_build("wolf", 150602),
                CharacterBuild::new("aha", 151112),
            ];
            if reverse_builds {
                builds.reverse();
            }
            let mut team = super::elation_team(200.);
            team.moment.as_mut().unwrap().performers.push(AhaPerformer {
                owner: "wolf".into(),
                action: "wrong".into(),
                number: 7,
                promoted_action: None,
            });
            super::rejected_install(&mut s, |s| s.install_lineup(&builds, team.clone()));
            team.moment.as_mut().unwrap().performers[0].action = "silver_wolf_999/elation".into();
            s.install_lineup(&builds, team).unwrap();
            let performers = &s.mechanics.aha_moment.as_ref().unwrap().performers;
            assert_eq!(performers.len(), 1);
            assert_eq!(performers[0].owner, "wolf");
            assert_eq!(performers[0].number, 7);
            assert_eq!(performers[0].action, "silver_wolf_999/elation");
            simulate(&s, 42).unwrap();
        }
    }
}

#[test]
fn back_row_bonuses_stack_but_speed_and_initial_resources_stay_with_their_owner() {
    use BattleRow::{Back, Front};
    for reverse_slots in [false, true] {
        for reverse_builds in [false, true] {
            let mut party = vec![
                (unit("fixed", 70.), Front),
                (unit("luo", 80.), Back),
                (unit("tribbie", 90.), Back),
            ];
            if reverse_slots {
                party.swap(1, 2);
            }
            let mut s = super::quantum_scene(party, 1);
            for panel in &mut s.mechanics.currency_wars {
                panel.independent_multiplier = 1.25;
            }
            s.mechanics.base_speed.insert("luo".into(), 65.);
            s.mechanics.base_speed.insert("fixed".into(), 55.);
            s.mechanics
                .dynamic_values
                .insert("fixed".into(), [("marker".into(), 37.)].into());
            let fixed = format!("{:?}", s.allies[0]);
            let mut luo = super::build_at("luo", 120302, Some(0.));
            luo.eidolons = 3;
            luo.stars = 2;
            let mut tribbie = super::build_at("tribbie", 140302, Some(0.));
            tribbie.eidolons = 5;
            let mut builds = [luo, tribbie];
            if reverse_builds {
                builds.reverse();
            }
            s.install_lineup_with_fixed_allies(&builds, TeamBuild::default())
                .unwrap();
            assert_eq!(format!("{:?}", s.allies[0]), fixed);
            assert_eq!(s.mechanics.dynamic_values["fixed"].len(), 1);
            close(s.mechanics.dynamic_values["fixed"][&"marker".into()], 37.);
            close(s.mechanics.base_speed["fixed"], 55.);
            close(s.mechanics.base_speed["luo"], 130.);
            for (u, panel) in s.allies.iter().zip(&s.mechanics.currency_wars) {
                let (speed, bonus) = match u.id.as_str() {
                    "fixed" => (70., 0.04),
                    "luo" => (160., 0.04),
                    "tribbie" => (90., 0.14),
                    _ => unreachable!(),
                };
                close(u.stats.speed, speed);
                close(panel.independent_multiplier, 1.25 + 0.03 + bonus);
            }
            simulate(&s, 42).unwrap();
        }
    }
}

#[test]
fn equipment_can_adjust_stats_but_cannot_replace_a_retained_member() {
    use BattleRow::{Back, Front};
    let lineup = [
        CharacterBuild::new("aha", 151112),
        CharacterBuild::new("reserve", 140202),
    ];
    let mut s = super::quantum_scene(
        vec![(unit("aha", 100.), Front), (unit("reserve", 90.), Back)],
        1,
    );
    for corrupt in 0..4 {
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_equipment(
                &lineup,
                super::elation_team(100.),
                |scene, i, original| {
                    assert_eq!((i, original), (0, 0));
                    match corrupt {
                        0 => scene.allies.swap(0, 1),
                        1 => scene.allies[1].id = "aha".into(),
                        2 => scene.allies[1].id = "replacement".into(),
                        _ => {
                            scene.allies.pop();
                        }
                    }
                    Ok(())
                },
            )
        });
    }
    s.install_lineup_with_equipment(&lineup, super::elation_team(100.), |scene, i, _| {
        scene.allies[i].stats.attack += 12.;
        Ok(())
    })
    .unwrap();
    close(s.allies[0].stats.attack, 22.);
    assert_eq!(s.allies[1].id, "reserve");
    assert!(!s.is_participant(1));
    simulate(&s, 42).unwrap();
}

#[test]
fn opposing_ids_are_checked_before_committing_either_installation_path() {
    let mut s = super::quantum_scene(vec![(unit("hero", 100.), BattleRow::Front)], 1);
    s.waves.push(vec![unit("hero", 1.)]);
    let builds = [CharacterBuild::new("hero", 151112)];
    let team_error = super::rejected_install(&mut s, |s| {
        s.install_lineup(&builds, super::elation_team(100.))
    });
    let fixed_error = super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(&builds, super::elation_team(100.))
    });
    assert_eq!(team_error, fixed_error);
    assert!(team_error.contains("hero") && team_error.contains("wave 2"));
    s.waves[1][0].id = "f0".into();

    s.install_lineup(&builds, super::elation_team(100.))
        .unwrap();
}
