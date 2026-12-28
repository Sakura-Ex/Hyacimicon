use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
fn raw() -> Scenario {
    party(&[105., 100., 95.])
}

fn party(speeds: &[f64]) -> Scenario {
    let mut allies: Vec<_> = speeds
        .iter()
        .enumerate()
        .map(|(i, &speed)| unit(UnitId(i), speed))
        .collect();
    for u in &mut allies {
        u.actions.clear();
    }
    let mut foe = unit(UnitId(allies.len()), 1.);
    foe.stats.max_hp = 10_000_000.;
    foe.initial_hp = foe.stats.max_hp;
    let mut s = scenario(allies, vec![vec![foe]]);
    s.ally_skill_points.initial = 3;
    s.max_actions = 16;
    s.max_av = 500.;
    s
}
fn moment() -> AhaMoment {
    AhaMoment {
        speed: 100.,
        base_damage: 100.,
        ..Default::default()
    }
}

// 三人混编迁移前的独立输出，来自 b5bbdfde 的无诊断构建。无装备、无场地修正。
#[test]
fn three_characters_match_pre_migration_battles() {
    let mut s = raw();
    // 固定迁移前的收债人和令使，单独对照伤害、资源和后续随机流。
    let mut input = settings();
    input.scores.insert(
        UnitId(0),
        AllyScore {
            damage_carry: 1.,
            ..Default::default()
        },
    );
    input.scores.insert(
        UnitId(1),
        AllyScore {
            carry_weight: 1.,
            ..Default::default()
        },
    );
    s.install_lineup(&team(), input).unwrap();
    for (seed, time, hp, wish, jade, aglaea) in [
        (1, 187.5, 9963773.229974998, 7., 130., 65.),
        (42, 187.5, 9962715.013124999, 7., 130., 65.),
        (123, 177.80360615989193, 9943624.828032503, 6., 110., 85.),
    ] {
        let r = simulate(&s, seed).unwrap();
        assert_eq!(r.actions, 16);
        close(r.elapsed_av, time);
        assert_eq!(r.ally_skill_points, 2);
        close(state(&r, UnitId(0)).hp, 920.);
        close(state(&r, UnitId(0)).ultimate_resource.unwrap(), wish);
        close(state(&r, UnitId(1)).energy, jade);
        close(state(&r, UnitId(2)).energy, aglaea);
        close(state(&r, UnitId(4)).hp, 1228.);
        // b5bbdfde 的三次追击各为 191.40625，依次持有 20、21、1 点好活。
        // 压轴含分摊为 455，种子 123 时暴击。只对这些命中补算新增笑点乘区。
        let extra = 191.40625 * (100. / 260. + 105. / 261. + 5. / 241.)
            + (if seed == 123 { 910. } else { 455. }) * 5. / 241.;
        assert!((state(&r, UnitId(3)).hp - (hp - extra)).abs() < 1e-7);
    }
}
#[cfg(feature = "diagnostics")]
#[test]
fn mixed_scene_survives_account_free_replay() {
    let s = mixed();
    let json = serde_json::to_vec(&s).unwrap();
    let saved = battle_core::diagnostics::ScenarioFile::from_slice(&json).unwrap();
    for seed in 0..16 {
        let run = |scene| serde_json::to_value(simulate(scene, seed).unwrap()).unwrap();
        assert_eq!(run(&s), run(&saved.battle));
    }
}

fn team() -> [CharacterBuild; 3] {
    [
        (UnitId(0), 151112),
        (UnitId(1), 131402),
        (UnitId(2), 140202),
    ]
    .map(|(owner, id)| CharacterBuild::new(owner, id))
}

fn mixed() -> Scenario {
    let mut s = raw();
    s.install_lineup(&team(), settings()).unwrap();
    s
}

#[test]
fn registration_keys_are_unique_and_cover_the_migrated_forms() {
    let mut seen = std::collections::BTreeSet::new();
    for r in CHARACTER_REGISTRY {
        assert!(seen.insert(r.id), "duplicate registration {}", r.id);
        assert_eq!(character_registration(r.id).unwrap().base_id, r.base_id);
    }
    for (id, base, row) in [
        (1321, 1321, BattleRow::Front),
        (132102, 1321, BattleRow::Front),
        (1511, 1511, BattleRow::Front),
        (1513, 1513, BattleRow::Front),
        (151302, 1513, BattleRow::Front),
        (1402, 1402, BattleRow::Front),
        (151112, 1511, BattleRow::Front),
        (151122, 1511, BattleRow::Front),
        (151132, 1511, BattleRow::Front),
        (131402, 1314, BattleRow::Back),
        (140202, 1402, BattleRow::Front),
        (150402, 1504, BattleRow::Back),
        (1005, 1005, BattleRow::Front),
        (100502, 1005, BattleRow::Front),
        (1107, 1107, BattleRow::Front),
        (110702, 1107, BattleRow::Front),
        (1213, 1213, BattleRow::Front),
        (121302, 1213, BattleRow::Front),
        (141402, 1414, BattleRow::Back),
        (1214, 1214, BattleRow::Front),
        (121402, 1214, BattleRow::Front),
    ] {
        let r = character_registration(id).unwrap();
        assert_eq!((r.base_id, r.row), (base, row));
    }
    assert!(character_registration(0).is_none());
}

#[test]
fn build_order_is_independent_of_party_order() {
    let expected = mixed();
    for indices in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut s = raw();
        let party = team();
        let input = indices.map(|i| party[i].clone());
        s.install_lineup(&input, settings()).unwrap();
        assert_eq!(s.allies[0].id, UnitId(0));
        assert_eq!(s.allies[1].id, UnitId(1));
        assert_eq!(s.allies[2].id, UnitId(2));
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, UnitId(3)).hp,
            state(&simulate(&expected, 42).unwrap(), UnitId(3)).hp,
        );
    }
}

#[test]
fn failed_lineups_never_leave_partial_installs_and_can_be_retried() {
    for case in 0..7 {
        let mut party = team();
        let mut s = raw();
        match case {
            0 => party[2].stars = 4,
            1 => party[1].owner = UnitId(0),
            2 => party[2].id = u32::MAX,
            3 => party[2].levels.memosprite_skill = 0,
            4 => party[1].owner = UnitId(s.allies.len() + s.waves[0].len()),
            5 => party[2].eidolons = 7,
            _ => party[0].initial_energy = Some(f64::NAN),
        }
        assert!(s.install_lineup(&party, settings()).is_err(), "case {case}");
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::to_value(raw()).unwrap()
        );
        assert!(s.mechanics.memosprites.is_empty());
        assert!(s.mechanics.finale.is_none());
        assert!(s.allies.iter().all(|u| u.actions.is_empty()));
        s.install_lineup(&team(), settings()).unwrap();
        assert!(s.install_lineup(&team(), settings()).is_err());
        simulate(&s, 42).unwrap();
    }
}

#[test]
fn base_builds_work_without_a_war_panel_and_keep_account_levels() {
    let mut s = party(&[105., 100.]);
    let mut a = CharacterBuild::new(UnitId(0), 1511);
    a.eidolons = 6;
    let mut b = CharacterBuild::new(UnitId(1), 1402);
    b.levels.basic = 1;
    b.levels.talent = 1;
    b.traces.b3 = false;
    b.initial_energy = Some(0.);
    s.install_lineup(&[b, a], settings()).unwrap();
    assert!(s.mechanics.currency_wars.is_empty());
    let debt = s.mechanics.hp_occupation.as_ref().unwrap();
    close(debt.minimum, 0.2);
    close(debt.phase_limit, 0.2);
    close(s.mechanics.memosprites[0].unit.stats.max_hp, 180.);
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn all_variants_and_stars_are_selected_by_id() {
    for (id, values) in [
        (151112, [175., 280., 385.]),
        (151122, [200., 320., 440.]),
        (151132, [250., 400., 4000.]),
    ] {
        for (star, front) in (1..=3).zip(values) {
            let mut s = raw();
            let mut builds = team();
            builds[0].id = id;
            for b in &mut builds {
                b.stars = star;
            }
            s.install_lineup(&builds, settings()).unwrap();
            let p = &s.mechanics.currency_wars;
            close(p[0].front.base, front);
            close(p[1].back.base, [200., 320., 2000.][usize::from(star - 1)]);
            close(p[2].front.base, [200., 320., 2000.][usize::from(star - 1)]);
            assert_eq!(p[1].row, BattleRow::Back);
            assert!(s.mechanics.automatic_allies.contains(&UnitId(1)));
            close(s.allies[1].initial_energy, 70.);
            close(s.allies[2].initial_energy, 330.);
        }
    }
}

#[test]
fn initial_energy_seeds_personal_resources_before_the_first_decision() {
    use battle_core::{decision::DecisionPoint, engine::BattleSession};
    for (role, ready) in [(1220, 6.), (122002, 6.), (1308, 9.), (130802, 9.)] {
        for initial in [None, Some(0.), Some(3.)] {
            let mut hero = unit(UnitId(0), 100.);
            hero.initial_energy = ready;
            let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
            let b = super::build_at(UnitId(0), role, initial);
            s.install_lineup(&[b], TeamBuild::default()).unwrap();
            let expected = initial.unwrap_or(ready);
            close(s.mechanics.resources[&UnitId(0)].initial, expected);
            close(s.allies[0].initial_energy, 0.);
            let mut session = BattleSession::new(&s, 42).unwrap();
            let first = super::next_decision(&mut session);
            let actor = super::observed(&first, UnitId(0));
            close(actor.ultimate_resource.unwrap(), expected);
            assert_eq!(
                first.point == DecisionPoint::Insert,
                initial.is_none(),
                "role {role}"
            );
        }
    }
}

#[test]
fn existing_adjustments_survive_and_a_real_zero_overrides_trial_energy() {
    let mut s = raw();
    let mut builds = team();
    s.mechanics.currency_wars = vec![
        CurrencyWarsPanel {
            damage_bonus: 0.17,
            lucky_hit_rate: 0.,
            ..Default::default()
        };
        3
    ];
    builds[1].initial_energy = Some(0.);
    builds[2].initial_energy = Some(0.);
    builds[2].traces.b3 = false;
    builds[1].eidolons = 2;
    s.install_lineup(&builds, settings()).unwrap();
    for p in &s.mechanics.currency_wars {
        close(p.damage_bonus, 0.17);
        close(p.lucky_hit_rate, 0.);
    }
    assert_eq!(s.mechanics.currency_wars[1].eidolons, 2);
    let panel = s.mechanics.memosprites[0].currency_wars.as_ref().unwrap();
    close(panel.damage_bonus, 0.17);
    close(s.allies[1].initial_energy, 0.);
    close(s.allies[2].initial_energy, 0.);
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).energy, 0.);
}

fn settings() -> TeamBuild {
    TeamBuild {
        moment: Some(moment()),
        ..Default::default()
    }
}
#[test]
fn team_parameters_do_not_require_inspecting_the_roster() {
    let mut s = party(&[105., 100.]);
    let builds = [
        CharacterBuild::new(UnitId(0), 140202),
        CharacterBuild::new(UnitId(1), 131402),
    ];
    s.install_lineup(&builds, settings()).unwrap();
    assert!(s.mechanics.aha_moment.is_none());
    assert!(s.mechanics.finale.is_none());
    simulate(&s, 42).unwrap();
}

#[test]
fn designation_uses_final_weights_then_squared_team_or_season_tags() {
    let weights = |input| {
        let mut s = super::quantum_scene(
            (0..3)
                .map(|i| (unit(UnitId(i), 100.), BattleRow::Front))
                .collect(),
            1,
        );
        let builds = team();
        s.install_lineup_with_fixed_allies(&builds[..1], input)
            .unwrap();
        s.mechanics.finale.unwrap().designation.unwrap().weights
    };
    let season = mixed()
        .mechanics
        .finale
        .unwrap()
        .designation
        .unwrap()
        .weights;
    close(season[&UnitId(1)], 0.64);
    close(season[&UnitId(2)], 1.);
    let mut explicit = settings();
    for (id, tag) in [(0, 99.), (1, f64::MAX * 0.5), (2, f64::MAX)] {
        explicit.scores.insert(
            UnitId(id),
            AllyScore {
                damage_carry: tag,
                carry_weight: if id == 0 { 100. } else { 0. },
                ..Default::default()
            },
        );
    }
    let mut incomplete = explicit.clone();
    incomplete.scores.remove(&UnitId(1));
    assert!(weights(incomplete).is_empty());
    let raw = weights(explicit.clone());
    close(raw[&UnitId(1)], 0.25);
    close(raw[&UnitId(2)], 1.);
    explicit.scores.get_mut(&UnitId(1)).unwrap().carry_weight = 2.;
    explicit.scores.get_mut(&UnitId(2)).unwrap().carry_weight = 3.;
    let provided = weights(explicit);
    close(provided[&UnitId(1)], 2.);
    close(provided[&UnitId(2)], 3.);
}

#[test]
fn both_automatic_selectors_use_team_scores_without_per_character_setup() {
    let mut s = raw();
    s.allies[0].stats.speed = 400.;
    s.max_actions = 1;
    let mut input = settings();
    for (owner, carry_weight, max_skill_tag_weight, damage_carry) in [
        (UnitId(0), 0., 6., 0.),
        (UnitId(1), 1., 0., 0.),
        (UnitId(2), 3., 3., 1.),
    ] {
        input.scores.insert(
            owner,
            AllyScore {
                carry_weight,
                max_skill_tag_weight,
                damage_carry,
                ..Default::default()
            },
        );
    }
    s.install_lineup(&team(), input).unwrap();
    let r = simulate(&s, 42).unwrap();
    let receiver = state(&r, UnitId(2));
    close(receiver.speed, 145.);
    assert!(receiver.modifiers.iter().any(|m| m.id == AHA_EMANATOR));
}

#[test]
fn late_failure_after_installing_aha_and_jade_is_atomic() {
    let mut s = raw();
    // 首波和后续波的敌人分别占用预留给衣匠的编号，均须在装配时拒绝。
    s.waves[0][0].id = UnitId(4);
    let error = s.install_lineup(&team(), settings()).unwrap_err();
    assert!(error.contains("expected 3, got 4"), "{error}");
    assert!(s.mechanics.finale.is_none());
    assert!(s.mechanics.triggers.is_empty());
    assert!(s.mechanics.currency_wars.is_empty());
    assert!(s.mechanics.automatic_allies.is_empty());
    assert!(s.allies.iter().all(|u| u.actions.is_empty()));
    s.waves[0][0].id = UnitId(3);
    s.waves.push(vec![unit(UnitId(5), 1.)]);
    let before = format!("{s:?}");
    let error = s.install_lineup(&team(), settings()).unwrap_err();
    assert!(error.contains("expected 4, got 5"), "{error}");
    assert_eq!(format!("{s:?}"), before);
    s.waves.pop();
    // 编号冲突由入口校验拦截。另在第三位角色安装时制造资源冲突，检验前两位的改动也会回滚。
    s.mechanics
        .resources
        .insert(UnitId(2), ResourceDefinition::paid(0., 10., 8.));
    let error = super::rejected_install(&mut s, |s| s.install_lineup(&team(), settings()));
    assert!(
        error.contains("incompatible Aglaea configuration"),
        "{error}"
    );
    s.mechanics.resources.remove(&UnitId(2));
    s.install_lineup(&team(), settings()).unwrap();
    simulate(&s, 42).unwrap();
}

#[test]
fn linked_control_must_respect_the_same_immunity_as_a_direct_hit() {
    for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
        let mut s = party(&[105.]);
        let mut b = CharacterBuild::new(UnitId(0), 1402);
        b.initial_energy = Some(350.);
        s.install_lineup(&[b], TeamBuild::default()).unwrap();
        let lock = restrict_turn(&mut s, "net", Permission::Action, Target::AllEnemies, None);
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: UnitId(2),
                modifier: "cw/status/net".into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode,
            });
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("trap", vec![lock])];
        s.max_av = 51.;
        let r = simulate(&s, 42).unwrap();
        let controlled = |id| {
            state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id == "cw/status/net")
        };
        assert!(controlled(UnitId(0)));
        assert!(!controlled(UnitId(2)), "mode {mode:?}");
    }
}

#[test]
fn exit_refund_reads_remaining_regen_after_shared_links_end() {
    use battle_core::{mechanics::attributes::Attribute, modifiers::Property};
    for (mode, refund) in [(StatusLinkMode::Shared, 20.), (StatusLinkMode::Copy, 30.)] {
        let mut s = party(&[105.]);
        let mut b = CharacterBuild::new(UnitId(0), 1402);
        b.initial_energy = Some(350.);
        s.install_lineup(&[b], TeamBuild::default()).unwrap();
        let buff = timed_status(
            &mut s,
            "charge",
            StatusKind::Buff,
            10,
            &[Property::Bonus(Attribute::EnergyRegenRate)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/charge")
            .unwrap()
            .properties[0]
            .value = battle_core::expression::Expression::Constant { value: 0.5 };
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: UnitId(2),
                modifier: "cw/status/charge".into(),
                direction: StatusLinkDirection::SpriteToOwner,
                mode,
            });
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(2).into(),
            subject: Some(UnitId(2).into()),
            event: BattleEvent::ActionStart,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![buff],
        });
        s.max_av = 99.99;
        let before = simulate(&s, 42).unwrap();
        assert!(state(&before, UnitId(0))
            .modifiers
            .iter()
            .any(|m| m.id == "cw/status/charge"));
        s.max_av = 100.01;
        let after = simulate(&s, 42).unwrap();
        assert_eq!(before.actions, after.actions);
        close(
            state(&after, UnitId(0)).energy - state(&before, UnitId(0)).energy,
            refund,
        );
    }
}

#[test]
fn a_late_heal_converted_to_blade_hp_loss_can_spend_a_charm_before_the_next_turn() {
    use BattleRow::{Back, Front};
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 500.), Front),
            (unit(UnitId(1), 1.), Front),
            (unit(UnitId(2), 1.), Back),
        ],
        1,
    );
    s.allies[1].initial_hp = 500.;
    for unit in &s.allies {
        s.mechanics.base_speed.insert(unit.id, unit.stats.speed);
    }
    s.max_av = 21.;
    s.max_actions = 5;
    s.install_lineup_with_fixed_allies(
        &[
            super::build_at(UnitId(1), 120502, Some(0.)),
            super::build_at(UnitId(2), 121702, Some(0.)),
        ],
        TeamBuild::default(),
    )
    .unwrap();
    // 开始时的 165 和最后一个行动结束监听的 235 共转为 200 点耗血，刚好到 30%。
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ActionEnd,
            vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 235.,
                target: Target::AllyLowestHp,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    // 护灵符按已损 700 治疗 70%，在刃身上再转成 245 点耗血。
    close(state(&r, UnitId(1)).hp, 55.);
    close(
        state(&r, UnitId(2)).dynamic_values[&"huohuo.back.charms".into()],
        0.,
    );
}

#[test]
fn self_recovery_precedes_group_rescue_in_either_registration_order() {
    use BattleRow::{Back, Front};
    for reverse in [false, true] {
        let (fu_xuan, huohuo) = if reverse {
            (UnitId(0), UnitId(1))
        } else {
            (UnitId(1), UnitId(0))
        };
        let mut fx = unit(fu_xuan, 100.);
        fx.initial_hp = 200.;
        let mut party = vec![(unit(huohuo, 100.), Back), (fx, Front)];
        if reverse {
            party.reverse();
        }
        let mut s = super::quantum_scene(party, 1);
        super::add_elements(&mut s, &[battle_core::elements::Element::Wind]);
        s.max_av = 1.;
        let builds = [
            super::build_at(huohuo, 121702, Some(0.)),
            super::build_at(fu_xuan, 120802, Some(0.)),
        ];
        s.install_lineup_with_fixed_allies(&builds, TeamBuild::default())
            .unwrap();
        let owners: Vec<_> = s
            .mechanics
            .persistent_listeners
            .iter()
            .filter(|w| matches!(w.response, PersistentResponse::InsertEffects { .. }))
            .map(|w| w.owner)
            .collect();
        assert_eq!(
            owners,
            if reverse {
                [fu_xuan, huohuo]
            } else {
                [huohuo, fu_xuan]
            }
        );
        let r = simulate(&s, 42).unwrap();
        close(state(&r, fu_xuan).hp, 920.);
        close(
            state(&r, fu_xuan).dynamic_values[&"fu_xuan.huitian".into()],
            0.,
        );
        close(
            state(&r, huohuo).dynamic_values[&"huohuo.back.charms".into()],
            1.,
        );
        assert_eq!(r.actions, 0);
    }
}

#[test]
fn hanya_bonus_after_pam_ultimate_counts_towards_the_next_record() {
    use BattleRow::{Back, Front};
    for reverse in [false, true] {
        let mut s = super::quantum_scene(
            vec![
                (unit(UnitId(0), 1.), Front),
                (unit(UnitId(1), 200.), Back),
                (unit(UnitId(2), 1.), Back),
            ],
            1,
        );
        s.max_actions = 2;
        s.ally_skill_points.initial = 2;
        let mut team = [
            super::build_at(UnitId(1), 121502, Some(0.)),
            super::build_at(UnitId(2), 604202, Some(0.)),
        ];
        if reverse {
            team.reverse();
        }
        s.install_lineup_with_fixed_allies(
            &team,
            TeamBuild {
                level_base_attack: 100.,
                ..Default::default()
            },
        )
        .unwrap();
        // 寒鸦先挂承负，帕姆王的终结技是第二次施放。结算后才发放回点及附伤。
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(1).into()),
            ..Trigger::new(
                UnitId(2),
                BattleEvent::ActionEnd,
                vec![Effect::Energy {
                    amount: 120.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 3);
        close(
            state(&r, UnitId(2)).dynamic_values[&"pam.record_damage_snapshot".into()],
            0.,
        );
        close(
            state(&r, UnitId(2)).dynamic_values[&"pam.record_damage".into()],
            320. * 0.3,
        );
    }
}

#[test]
fn jade_local_curve_accepts_large_carry_tags_without_losing_the_original_team_value() {
    use battle_core::elements::Element;
    for value in [1., 2., 9., 11., 20., 40., 50., 60., 80., 100., 200.] {
        for reverse in [false, true] {
            let mut s = super::elation_scene(
                (0..3)
                    .map(|i| (unit(UnitId(i), 100. - 10. * i as f64), BattleRow::Front))
                    .collect(),
                2,
                true,
            );
            super::add_elements(&mut s, &[Element::Ice]);
            let ally = UnitId(2);
            let mut team = TeamBuild::default();
            team.scores.insert(
                ally,
                AllyScore {
                    damage_carry: value,
                    ..Default::default()
                },
            );
            let mut cyrene = super::build_at(UnitId(0), 1415, None);
            cyrene.levels.memosprite_skill = 6;
            cyrene.levels.memosprite_talent = 6;
            let mut builds = [cyrene, super::build_at(UnitId(1), 1314, Some(0.))];
            if reverse {
                builds.reverse();
            }
            s.install_lineup_with_fixed_allies(&builds, team).unwrap();
            let sprite = s.mechanics.memosprites[0].unit.id;
            let weights = s.mechanics.ally_target_weights[&sprite]
                .values()
                .next()
                .unwrap();
            let expected = if value >= 10. { 5. } else { 0.01 };
            close(weights[&ally], expected + 2. * value / 300.);
            let r = simulate(&s, 42).unwrap();
            assert!(state(&r, ally).alive);
        }
    }
}

#[test]
fn collector_curve_keeps_the_gap_and_rejects_invalid_team_inputs_atomically() {
    for carry in [-1., 0.75, f64::INFINITY, f64::NAN] {
        let mut s = raw();
        let mut t = settings();
        t.scores.entry(UnitId(2)).or_default().damage_carry = carry;
        let error = super::rejected_install(&mut s, |s| s.install_lineup(&team(), t));
        let expected = if carry.is_finite() {
            "unsupported Jade AI inputs"
        } else {
            "invalid ally score"
        };
        assert!(error.contains(expected), "{error}");
        s.install_lineup(&team(), settings()).unwrap();
    }
}
