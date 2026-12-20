//! 饮月。攻击力 10，远端靶区分扩散和全体攻击。
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

#[cfg(feature = "diagnostics")]
#[test]
fn twin_dragons_and_substitute_costs_survive_scenario_replay() {
    let mut s = scene(build(121302), 3, TeamBuild::default());
    s.max_actions = 18;
    for foe in &mut s.waves[0] {
        foe.stats.max_hp = 1e8;
        foe.initial_hp = 1e8;
    }
    let file = battle_core::diagnostics::ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap())
        .unwrap();
    for seed in [1, 42, 123] {
        let r = simulate(&s, seed).unwrap();
        assert_eq!(r.actions, 18);
        let replay = simulate(&file.battle, seed).unwrap();
        assert_eq!(
            serde_json::to_value(r).unwrap(),
            serde_json::to_value(replay).unwrap()
        );
    }
}

#[test]
fn imaginary_weakness_crit_bonus_is_decided_per_enemy() {
    let mut b = build(1213);
    b.traces.b3 = true;
    let mut s = scene(b, 3, TeamBuild::default());
    s.allies[0].stats.crit_rate = 1.;
    for f in &s.waves[0] {
        let weaknesses = if f.id == "f1" {
            vec![battle_core::elements::Element::Imaginary]
        } else {
            vec![]
        };
        s.mechanics
            .natural_weaknesses
            .insert(f.id.clone(), weaknesses);
    }
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next_turn(&mut session);
    let op = d
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].sp_cost == 3)
        .unwrap()
        .clone();
    session.submit_targeted(d.id, op, "f2").unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let r = session.into_result().unwrap();
    close(loss(&r, 1) - loss(&r, 3), 26.1 * 0.24);
    close(loss(&r, 2), 143.1904);
}

#[test]
fn fourth_eidolon_keeps_roar_until_the_end_of_the_next_turn() {
    let second = |rank| {
        let mut b = build(1213);
        b.eidolons = rank;
        let mut s = scene(b, 3, TeamBuild::default());
        s.allies[0].stats.crit_rate = 1.;
        let first = simulate(&s, 42).unwrap();
        s.max_actions = 2;
        let both = simulate(&s, 42).unwrap();
        (0..5)
            .map(|i| loss(&both, i) - loss(&first, i))
            .sum::<f64>()
    };
    close(second(4) - second(3), 11. * 1.14 * 4. * 0.132);
}

#[test]
fn extra_rank_tracks_team_spending_and_preserves_multiple_thresholds() {
    for points in [4, 5, 10] {
        let mut b = build(1213);
        b.ex_rank = true;
        let mut s = scene(b, 0, TeamBuild::default());
        s.ally_skill_points = SkillPoints {
            initial: points,
            maximum: 10,
        };
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![Action {
            kind: ActionKind::Skill,
            sp_cost: points,
            ..idle()
        }];
        s.max_av = 55.;
        s.max_actions = 10;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1 + u32::from(points / 5));
        close(state(&r, "moon").energy, f64::from(points / 5) * 5.);
        assert_eq!(r.ally_skill_points, 0);
        assert_eq!(loss(&r, 4) > 0., points >= 5);
    }
}

#[test]
fn teammate_ultimate_only_amplifies_the_next_full_basic_at_e6() {
    let with = |rank, charged| {
        let mut b = build(1213);
        b.eidolons = rank;
        let mut s = scene(b, 3, TeamBuild::default());
        if charged {
            s.allies[1].initial_energy = 100.;
            s.allies[1].actions.push(Action {
                id: "ally_ult".into(),
                kind: ActionKind::Ultimate,
                energy_cost: 100.,
                ..idle()
            });
            s.max_actions = 2;
        }
        let r = simulate(&s, 42).unwrap();
        (0..5).map(|i| loss(&r, i)).sum::<f64>()
    };
    close(with(5, true), with(5, false));
    close(with(6, true) / with(6, false), 1.2);
}

#[test]
fn healing_branch_increases_the_companions_speed_and_front_shield() {
    let first = |path| {
        let s = scene(
            build(121302),
            0,
            TeamBuild {
                imbibitor_lunae: path,
                ..Default::default()
            },
        );
        let r = simulate(&s, 42).unwrap();
        (s.allies[2].stats.speed, state(&r, "friend").shield)
    };
    let normal = first(ImbibitorLunaePath::Counter);
    let healed = first(ImbibitorLunaePath::Healing);
    assert!(normal.1 > 0.);
    assert!(healed.0 > normal.0 && healed.1 > normal.1);
}

fn next_turn(session: &mut BattleSession<'_>) -> battle_core::decision::Decision {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if d.point != battle_core::decision::DecisionPoint::Insert {
            return d.clone();
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    panic!("missing turn")
}

#[test]
fn ten_paid_points_guarantee_a_combo_and_six_fresh_scales_before_selection() {
    let mut s = war(3, 5, ImbibitorLunaePath::Combo);
    for f in &mut s.waves[0] {
        f.stats.max_hp = 1e8;
        f.initial_hp = 1e8;
    }
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let first = next_turn(&mut session);
    let op = first
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].sp_cost == 13)
        .unwrap()
        .clone();
    session.submit_targeted(first.id, op, "f2").unwrap();
    let second = next_turn(&mut session);
    assert_eq!(
        second.point,
        battle_core::decision::DecisionPoint::ExtraTurn
    );
    let op = second
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].sp_cost == 6)
        .unwrap()
        .clone();
    session.submit_targeted(second.id, op, "f2").unwrap();
    assert!(!matches!(
        session.advance().unwrap(),
        BattleStep::Decision(_)
    ));
    let r = session.into_result().unwrap();
    close(
        state(&r, "moon").dynamic_values[CURRENCY_WARS_COMBO_RATE],
        0.,
    );
    assert_eq!(r.ally_skill_points, 0);
    close(r.elapsed_av, 100.);
}

#[test]
fn two_actions_charge_the_joint_attack_once_and_shield_only_the_front() {
    for (path, shield) in [
        (ImbibitorLunaePath::Counter, 300.),
        (ImbibitorLunaePath::Summon, 375.),
    ] {
        let mut s = war(1, 0, path);
        assert_eq!(s.allies.len(), 3);
        let back = &s.allies[2].id;
        assert!(s.mechanics.automatic_allies.contains(back));
        let before = simulate(&s, 42).unwrap();
        close(state(&before, "friend").shield, 0.);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "friend").shield, shield);
        close(state(&r, back).shield, 0.);
        close(state(&r, back).dynamic_values["twin_dragons.charge"], 0.);
        assert!((0..5).all(|i| loss(&r, i) > 0.));
    }
}

#[test]
fn equipment_is_copied_once_per_owner_and_excess_items_roll_back() {
    fn equip(s: &mut Scenario, index: usize, id: u32) -> Result<(), String> {
        assert_eq!(id, 42);
        s.allies[index].stats.attack += 1.;
        Ok(())
    }
    let mut t = TeamBuild::default();
    let mut twin = TwinDragonsBuild::default();
    let item = TwinDragonsEquipment {
        id: 42,
        install: equip,
    };
    twin.equipment.push(item.clone());
    t.twin_dragons = Some(twin.clone());
    let base = scene(build(121302), 0, TeamBuild::default());
    let with = scene(build(121302), 0, t.clone());
    for (i, delta) in [1., 0., 1.].into_iter().enumerate() {
        close(
            with.allies[i].stats.attack,
            base.allies[i].stats.attack + delta,
        );
    }
    twin.equipment.push(item);
    t.twin_dragons = Some(twin);
    let mut s = super::quantum_scene(vec![(unit("moon", 100.), BattleRow::Front)], 1);
    assert!(s.install_lineup(&[build(121302)], t).is_err());
    assert_eq!(s.allies.len(), 1);
    close(s.allies[0].stats.attack, 10.);
    assert!(s.mechanics.skill_point_substitutes.is_empty());
}

fn war(stars: u8, sp: u8, path: ImbibitorLunaePath) -> Scenario {
    let mut b = build(121302);
    b.stars = stars;
    let mut twin = TwinDragonsBuild {
        level_base_attack: 1.,
        ..Default::default()
    };
    twin.stats.speed = 1.;
    scene(
        b,
        sp,
        TeamBuild {
            imbibitor_lunae: path,
            twin_dragons: Some(twin),
            ..Default::default()
        },
    )
}

#[test]
fn preselected_extra_turn_can_use_scales_before_the_affordability_check() {
    let mut s = war(1, 0, ImbibitorLunaePath::Counter);
    let basic = s.allies[0]
        .actions
        .iter()
        .find(|a| a.sp_cost == 3)
        .unwrap()
        .id
        .clone();
    s.mechanics.triggers.push(Trigger {
        owner: "moon".into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some(basic),
            target: Target::SelfUnit,
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, "moon").energy, 40.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn three_stars_enable_all_paths_without_a_previous_choice() {
    for path in [
        ImbibitorLunaePath::Summon,
        ImbibitorLunaePath::Combo,
        ImbibitorLunaePath::Counter,
        ImbibitorLunaePath::Healing,
    ] {
        let mut s = war(3, 0, path);
        assert!(s.mechanics.dynamic_values["moon"].contains_key(CURRENCY_WARS_COMBO_RATE));
        assert!(s.allies[0]
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::FollowUp));
        close(s.allies[2].stats.speed, 14.4);
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e8;
            foe.initial_hp = 1e8;
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "friend").shield, 450.);
    }
}

#[test]
fn legal_costs_include_start_of_turn_scales_but_only_real_points_leave_the_pool() {
    for (stars, sp, max_cost, chosen, left) in [
        (1, 2, 4, 1, 2),
        (1, 2, 4, 4, 0),
        (2, 5, 7, 5, 2),
        (3, 5, 13, 12, 1),
    ] {
        let s = war(stars, sp, ImbibitorLunaePath::Counter);
        assert_eq!(s.ally_skill_points.maximum, if stars == 3 { 10 } else { 5 });
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next_turn(&mut session);
        let id = d.id;
        let mut costs = std::collections::BTreeMap::new();
        for op in &d.legal {
            if op.actor == 0 {
                let a = &s.allies[0].actions[op.action];
                if a.kind == ActionKind::Basic {
                    costs.insert(a.sp_cost, op.clone());
                }
            }
        }
        assert_eq!(
            costs.keys().copied().collect::<Vec<_>>(),
            (0..=max_cost).collect::<Vec<_>>()
        );
        session
            .submit_targeted(id, costs.remove(&chosen).unwrap(), "f2")
            .unwrap();
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let r = session.into_result().unwrap();
        assert_eq!(r.ally_skill_points, left);
        assert_eq!(loss(&r, 0) > 0., chosen > 3);
        if chosen == 4 {
            // 六级主倍率 500% + 90%，副倍率 180% + 45%。亢心按各段权重折算。
            close(loss(&r, 2) / loss(&r, 0), 5.9 * 1.3018 / (2.25 * 1.45));
        }
    }
}

#[test]
fn counter_counts_complete_attacks_and_returns_fire_to_the_fifth_attacker() {
    for count in [4, 5, 6, 10] {
        let mut s = war(1, 0, ImbibitorLunaePath::Counter);
        let f = &mut s.waves[0][3];
        f.stats.speed = 200.;
        f.actions = vec![action(
            "flurry",
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(1., Target::AllEnemies); 3]
                };
                count
            ],
        )];
        s.max_av = 55.;
        s.max_actions = 20;
        let r = simulate(&s, 42).unwrap();
        if count == 4 {
            close(loss(&r, 3), 0.);
        } else {
            // 第二次反击使双龙吟从 8 到 12，所有目标额外受到 15 + 15。
            let joint = if count == 10 { 30. } else { 0. };
            close((loss(&r, 3) - joint) / (loss(&r, 0) - joint), 640. / 240.);
            assert!(loss(&r, 0) > 0.);
            close(loss(&r, 0), loss(&r, 4));
        }
        assert_eq!(r.actions, 1 + (count / 5) as u32);
    }
}

#[test]
fn fourth_hit_already_uses_the_first_crit_damage_stack() {
    let mut s = scene(build(1213), 3, TeamBuild::default());
    s.allies[0].stats.crit_rate = 1.;
    let r = simulate(&s, 42).unwrap();
    let main = (0..5).map(|i| loss(&r, i)).fold(0., f64::max);
    // 叱咤在第 4 至 7 段攻击前依次增加 12%、24%、36%、48%。
    close(main, 65.09 * 2. + 13.0104);
}

#[test]
fn ultimate_scales_pay_first_without_inventing_a_skill_point() {
    for (rank, sp, left, energy) in [(0, 0, 0, 40.), (0, 2, 1, 45.), (2, 2, 2, 45.)] {
        let mut b = build(1213);
        b.eidolons = rank;
        b.initial_energy = Some(140.);
        let mut s = scene(b, sp, TeamBuild::default());
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, left);
        close(state(&r, "moon").energy, energy);
    }
}

#[test]
fn technique_supplies_a_scale_and_opening_trace_adds_energy() {
    let mut b = build(1213);
    b.technique = true;
    b.traces.b1 = true;
    let r = simulate(&scene(b, 0, TeamBuild::default()), 42).unwrap();
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, "moon").energy, 45.);
    assert!((0..5).all(|i| loss(&r, i) >= 11.99999));
}

#[test]
fn currency_form_rejects_back_row_without_leaving_a_partial_team() {
    let mut s = super::quantum_scene(vec![(unit("moon", 100.), BattleRow::Back)], 1);
    s.mechanics.ally_positions = vec![BattlePosition::Line {
        row: BattleRow::Back,
        slot: 0,
    }];
    let old = s.allies[0].actions.len();
    assert!(s
        .install_lineup(&[build(121302)], TeamBuild::default())
        .is_err());
    assert_eq!(s.allies.len(), 1);
    assert_eq!(s.allies[0].actions.len(), old);
    assert!(s.mechanics.skill_point_substitutes.is_empty());
}

fn build(id: u32) -> CharacterBuild {
    let mut b = CharacterBuild::new("moon", id);
    b.initial_energy = Some(0.);
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b.levels.basic = 6;
    b.levels.skill = 10;
    b.levels.talent = 10;
    b.levels.ultimate = 10;
    b
}
fn scene(b: CharacterBuild, sp: u8, team: TeamBuild) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit("moon", 100.), BattleRow::Front),
            (unit("friend", 1.), BattleRow::Front),
        ],
        5,
    );
    if b.id == 1213 {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = sp;
    s.install_lineup(&[b], team).unwrap();
    s
}
fn loss(r: &BattleResult, i: usize) -> f64 {
    100000. - state(r, &format!("f{i}")).hp
}
#[test]
fn base_auto_uses_the_strongest_affordable_basic_and_caps_at_three() {
    for (sp, left, energy, primary, side) in [
        (0, 1, 20., 10.7, 0.),
        (1, 0, 30., 28.626, 0.),
        (2, 0, 35., 45.6, 8.1),
        (3, 0, 40., 65.09, 26.1),
        (5, 2, 40., 65.09, 26.1),
    ] {
        let s = scene(build(1213), sp, TeamBuild::default());
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, left);
        close(state(&r, "moon").energy, energy);
        let mut dmg: Vec<_> = (0..5).map(|i| loss(&r, i)).collect();
        dmg.sort_by(f64::total_cmp);
        close(dmg[4], primary);
        close(dmg[3], side);
        close(dmg[1], 0.);
    }
}
#[test]
fn talent_advances_once_after_each_hit_even_when_three_enemies_take_damage() {
    for rank in [0, 1] {
        let mut b = build(1213);
        b.eidolons = rank;
        let s = scene(b, 3, TeamBuild::default());
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next_turn(&mut session);
        let id = d.id;
        let choices: Vec<_> = d
            .legal
            .iter()
            .filter(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == ActionKind::Basic)
            .cloned()
            .collect();
        assert_eq!(choices.len(), 4);
        let op = choices
            .into_iter()
            .max_by_key(|op| s.allies[0].actions[op.action].sp_cost)
            .unwrap();
        session.submit_targeted(id, op, "f2").unwrap();
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let r = session.into_result().unwrap();
        let (main, splash) = if rank == 0 {
            (65.09, 26.1)
        } else {
            (78.7, 33.3)
        };
        for (i, x) in [0., splash, main, splash, 0.].into_iter().enumerate() {
            close(loss(&r, i), x);
        }
    }
}
