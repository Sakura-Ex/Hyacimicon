//! 4.7 试用技能等级 5/8/8/8、忆灵 5/5。合成面板关闭暴击，分别观察行动与攻击。
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

const OWNER: UnitId = UnitId(0);

fn fixture(energy: f64, enemies: usize) -> Scenario {
    fixture_with_ally(energy, enemies, None)
}

fn fixture_with_ally(energy: f64, enemies: usize, ally: Option<(Unit, BattleRow)>) -> Scenario {
    let mut a = unit(OWNER, 100.);
    a.stats.attack = 100.;
    a.max_energy = 350.;
    a.initial_energy = energy;
    let mut party = vec![(a, BattleRow::Front)];
    party.extend(ally);
    let mut s = quantum_scene(party, enemies);
    for p in s.mechanics.element_profiles.values_mut() {
        p.damage_bonus = [(Element::Thunder, 0.)].into();
        p.resistance = [(Element::Thunder, 0.)].into();
    }

    s.mechanics.base_speed.insert(OWNER, 100.);
    s.ally_skill_points.initial = 2;
    s
}

fn war(stars: u8) -> CharacterBuild {
    let mut b = CharacterBuild::new(OWNER, 140202);
    b.stars = stars;
    b
}

fn base(energy: f64, eidolons: u8, enemies: usize) -> Scenario {
    let mut s = fixture(energy, enemies);
    s.mechanics.currency_wars.clear();
    s.install_lineup(
        &[{
            let mut b = CharacterBuild::new(OWNER, 1402);
            b.eidolons = eidolons;
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    s
}

#[test]
fn opening_energy_reads_earlier_changes_before_the_technique() {
    // 非零初值避开前台试用面板的 330 能量。衣匠入场后会在 0 AV 行动一次。
    let mut s = fixture(20., 1);
    s.max_av = 1.;
    s.install_lineup(
        &[{
            let mut b = war(1);
            b.technique = true;
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    for (priority, amount) in [(-81, 30.), (-61, -10.)] {
        s.mechanics.register_trigger_at(
            priority,
            Trigger::new(
                OWNER,
                BattleEvent::BattleStart,
                vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            ),
        );
    }
    let check = |s: &Scenario| {
        assert_eq!(
            s.mechanics.priority_triggers[&-92]
                .iter()
                .filter(|t| t.owner == EventId::Unit(OWNER)
                    && matches!(t.effects.as_slice(),[Effect::SummonMemosprite{id}] if *id==UnitId(2)))
                .count(),
            1
        );
        let r = simulate(s, 42).unwrap();
        close(state(&r, OWNER).energy, 175. - 10. + 30. + 10.);
        assert!(state(&r, UnitId(2)).hp > 0.);
        assert!(state(&r, UnitId(1)).hp < 100_000.);
        assert_eq!(r.actions, 1);
    };
    check(&s);
    #[cfg(feature = "diagnostics")]
    {
        let bytes = serde_json::to_vec(&s).unwrap();
        let file = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
        check(&file.battle);

        for key in [-92, -80, -60] {
            s.mechanics.priority_triggers.remove(&key);
        }
        let bytes = serde_json::to_vec(&s).unwrap();
        let file = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
        for key in [-92, -80, -60] {
            assert!(!file.battle.mechanics.priority_triggers.contains_key(&key));
        }
    }
}

#[test]
fn invalid_installations_are_atomic_and_allow_a_retry() {
    let mut s = fixture(175., 1);
    for stars in [0, 4] {
        assert!(s
            .install_lineup(&[war(stars)], TeamBuild::default())
            .is_err());
    }
    assert!(s
        .install_lineup(
            &[CharacterBuild::new(UnitId(2), 140202)],
            TeamBuild::default()
        )
        .is_err());
    assert!(s
        .install_lineup(
            &[{
                let mut b = war(1);
                b.eidolons = 7;
                b
            }],
            TeamBuild::default()
        )
        .is_err());
    // 本体只接受前台，错误阵位应回滚。
    s.mechanics.currency_wars[0].row = BattleRow::Back;
    assert!(s
        .install_lineup(&[CharacterBuild::new(OWNER, 1402)], TeamBuild::default())
        .is_err());
    assert!(s.mechanics.memosprites.is_empty());
    assert_eq!(s.allies[0].actions[0].id, "wait");
    s.mechanics.currency_wars[0].row = BattleRow::Front;
    s.install_lineup(&[war(1)], TeamBuild::default()).unwrap();
    assert!(s
        .install_lineup(&[CharacterBuild::new(OWNER, 1402)], TeamBuild::default())
        .is_err());
    assert_eq!(s.mechanics.memosprites.len(), 1);
    simulate(&s, 42).unwrap();
}

#[test]
fn v48_auto_basic_trades_thunder_weakness_for_a_large_hp_gap() {
    let mut s = fixture(0., 2);
    s.ally_skill_points.initial = 0;
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(2), vec![Element::Thunder]);
    s.install_lineup(&[war(1)], TeamBuild::default()).unwrap();
    for (hp, target) in [
        (90_000., UnitId(2)),
        (65_000., UnitId(1)),
        (40_000., UnitId(1)),
    ] {
        s.waves[0][0].initial_hp = hp;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, UnitId(1)).hp < hp, target == UnitId(1));
        assert_eq!(state(&r, UnitId(2)).hp < 100_000., target == UnitId(2));
    }
}

#[test]
fn v48_auto_ultimate_waits_for_heal_in_ascending_order() {
    let ally = UnitId(1);
    let mut healer = unit(ally, 1.);
    let mut ult = action("heal.ultimate", vec![damage(1., Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    healer.initial_energy = 100.;
    healer.actions.push(ult);
    let mut s = fixture_with_ally(350., 1, Some((healer, BattleRow::Front)));
    s.mechanics.ultimate_priority.insert(ally, 40);
    s.mechanics.larger_priority_first = false;
    s.install_lineup_with_fixed_allies(&[war(1)], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ally).energy, 0.);
    close(state(&r, OWNER).energy, 350.);
}

#[test]
fn ordinary_basic_preserves_above_half_energy_and_has_no_thread_without_sprite() {
    for initial in [0., 175., 240.] {
        let mut s = base(initial, 0, 1);
        s.ally_skill_points.initial = 0;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, OWNER).energy, initial.max(175.) + 20.);
        close(state(&r, UnitId(1)).hp, 100_000. - 90.);
        assert_eq!(r.ally_skill_points, 1);
    }
}

#[test]
fn summon_pulls_owner_then_sprite_to_the_same_av_and_only_spends_one_point() {
    let mut s = base(0., 0, 1);
    for (actions, energy, points) in [(1, 195., 1), (2, 215., 2), (3, 225., 2)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 100.);
        close(state(&r, OWNER).energy, energy);
        assert_eq!(r.ally_skill_points, points);
        let sprite = state(&r, UnitId(2));
        assert!(sprite.alive);
        close(sprite.max_hp, 1000. * 0.616 + 612.);
        close(sprite.speed, 35. + if actions == 3 { 52.8 } else { 0. });
        if actions == 1 {
            close(state(&r, UnitId(1)).hp, 100_000.);
        }
    }
}

fn witness(event: BattleEvent, subject: UnitId, amount: f64) -> Trigger {
    Trigger {
        owner: EventId::Unit(UnitId(1)),
        subject: Some(subject.into()),
        action: None,
        event,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount,
            target: Target::SelfUnit,
        }],
    }
}

#[test]
fn joint_basic_is_one_action_but_two_attacks_and_two_e1_refunds() {
    for eidolons in [0, 1, 2] {
        let mut s = fixture_with_ally(350., 1, Some((unit(UnitId(1), 1.), BattleRow::Front)));
        s.mechanics.currency_wars.clear();
        s.install_lineup_with_fixed_allies(
            &[{
                let mut b = CharacterBuild::new(OWNER, 1402);
                b.eidolons = eidolons;
                b
            }],
            TeamBuild::default(),
        )
        .unwrap();
        s.mechanics.triggers.extend([
            witness(BattleEvent::ActionStart, OWNER, 1.),
            witness(BattleEvent::ActionStart, UnitId(3), 3.),
            witness(BattleEvent::AfterAttack, OWNER, 10.),
            witness(BattleEvent::AfterAttack, UnitId(3), 50.),
        ]);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 2. + 10. + 50.);
        close(
            state(&r, OWNER).energy,
            5. + 20. + if eidolons > 0 { 40. } else { 0. },
        );
        assert_eq!(r.ally_skill_points, 2);
        assert!(state(&r, UnitId(2)).hp < 100_000.);
    }
}

#[test]
fn manual_ultimate_locks_normal_skills_and_preserves_the_chosen_blast_center() {
    let mut s = base(350., 0, 3);
    s.max_actions = 3;
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let mut used_ult = false;
    let mut used_joint = false;
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        let id = d.id;
        assert!(
            d.legal.iter().all(|op| op.actor == 0),
            "sprite should act automatically"
        );
        if !used_ult {
            let ult = d
                .legal
                .iter()
                .find(|op| s.allies[0].actions[op.action].id == AGLAEA_ULTIMATE)
                .unwrap()
                .clone();
            battle.submit(id, Some(ult)).unwrap();
            used_ult = true;
        } else if d.point == DecisionPoint::Insert {
            battle.submit(id, None).unwrap();
        } else {
            assert!(!used_joint);
            let timer = d
                .observation
                .axis
                .iter()
                .find(|axis| {
                    axis.id
                        == battle_core::model::EventId::Timer {
                            owner: battle_core::model::UnitId(0),
                            key: battle_core::variables::ValueKey::from("countdown"),
                        }
                })
                .unwrap();
            close(timer.speed, 100.);
            close(timer.waiting_av, 100.);
            assert_eq!(d.legal.len(), 1);
            let op = d.legal[0].clone();
            assert_eq!(s.allies[0].actions[op.action].id, AGLAEA_ENHANCED_BASIC);
            battle.submit_targeted(id, op, UnitId(3)).unwrap();
            used_joint = true;
        }
    }
    assert!(used_joint);
    let r = battle.into_result().unwrap();
    close(state(&r, UnitId(1)).hp, 100_000.);
    assert!(state(&r, UnitId(3)).hp < state(&r, UnitId(2)).hp);
    assert!(state(&r, UnitId(2)).hp < 100_000.);
    close(state(&r, OWNER).energy, 35.);
}

#[test]
fn star_panels_apply_to_the_front_only_and_can_play_multiple_turns() {
    for (stars, strength) in [(1, 200.), (2, 320.), (3, 2000.)] {
        let mut s = fixture(350., 3);
        s.max_actions = 15;
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e10;
            foe.initial_hp = 1e10;
        }
        s.install_lineup(&[war(stars)], TeamBuild::default())
            .unwrap();
        close(s.mechanics.currency_wars[0].front.base, strength);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 15);
        assert!(state(&r, UnitId(1)).hp < 1e10);
        assert!(state(&r, OWNER).alive);
    }
}

#[test]
fn fourth_eidolon_adds_the_owners_attack_to_speed_stacks() {
    for (rank, bonus) in [(0, 52.8), (3, 55.), (4, 110.), (5, 110.), (6, 110.)] {
        let mut s = base(350., rank, 1);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).speed, 35. + bonus);
        close(
            state(&r, OWNER).speed,
            match rank {
                0 | 3 => 113.75,
                4 => 127.5,
                _ => 130.,
            },
        );
    }
}

#[test]
fn countdown_expires_between_turns_and_returns_twenty_energy() {
    let mut s = base(350., 0, 1);
    s.max_actions = 100;
    s.max_av = 99.99;
    let before = simulate(&s, 42).unwrap();
    assert!(state(&before, UnitId(2)).alive);
    assert!(state(&before, OWNER).speed > 100.);
    s.max_av = 100.01;
    let after = simulate(&s, 42).unwrap();
    assert!(!state(&after, UnitId(2)).alive);
    assert_eq!(before.actions, after.actions);
    close(state(&after, OWNER).speed, 100.);
    close(
        state(&after, OWNER).energy,
        state(&before, OWNER).energy + 20.,
    );

    // 62.5 AV 时对召唤物全拉条，不能提前结算阿格莱雅的终结技倒计时。
    s.waves[0][0].stats.speed = 160.;
    s.max_av = 99.99;
    let control = simulate(&s, 42).unwrap();
    s.mechanics.triggers.push(Trigger {
        subject: Some(EventId::Unit(UnitId(1))),
        uses: 1,
        ..Trigger::new(
            OWNER,
            BattleEvent::ActionEnd,
            vec![
                Effect::AdvanceAxes {
                    target: Target::SelfUnit,
                    scope: AxisScope::Summons,
                    fraction: 1.,
                },
                Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                },
            ],
        )
    });
    let advanced = simulate(&s, 42).unwrap();
    close(
        state(&advanced, OWNER).energy,
        state(&control, OWNER).energy + 1.,
    );
    assert!(state(&advanced, UnitId(2)).alive);
    s.max_av = 100.01;
    assert!(!state(&simulate(&s, 42).unwrap(), UnitId(2)).alive);

    // 62.5 AV 充满能量后先放弃插入。衣匠离场时再次询问，此时可以重新开大。
    s.mechanics
        .triggers
        .last_mut()
        .unwrap()
        .effects
        .push(Effect::Energy {
            amount: 350.,
            target: Target::SelfUnit,
        });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut asked = false;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert {
            let ult = d
                .legal
                .iter()
                .find(|op| s.allies[0].actions[op.action].id == AGLAEA_ULTIMATE);
            if d.observation.now == 100. {
                assert!(!asked && ult.is_some());
                assert!(d.observation.axis.iter().all(|a| a.id
                    != battle_core::model::EventId::Timer {
                        owner: battle_core::model::UnitId(0),
                        key: battle_core::variables::ValueKey::from("countdown")
                    }));
                asked = true;
            }
            let choice = ult.filter(|_| d.observation.now == 0.).cloned();
            session.submit(id, choice).unwrap();
        } else {
            let choice = d.legal[0].clone();
            session.submit(id, Some(choice)).unwrap();
        }
    }
    assert!(asked);
}

#[test]
fn true_damage_on_splash_uses_both_attackers_once_and_pre_conversion_edge() {
    // 副目标无织线附伤。首次连携各方扩散 81%，行迹按双方当前速度加攻。
    for (stars, scale, extra) in [(1, 2.5, 0.156), (2, 4., 0.336), (3, 25., 2.5)] {
        let mut s = fixture(350., 2);
        s.max_actions = 2;
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1_000_000.;
            foe.initial_hp = 1_000_000.;
        }
        s.install_lineup(&[war(stars)], TeamBuild::default())
            .unwrap();
        s.mechanics.currency_wars[0].lucky_hit_rate = 0.;
        let r = simulate(&s, 42).unwrap();
        let v = &state(&r, OWNER).dynamic_values;
        close(
            v[&AGLAEA_EDGE.into()],
            match stars {
                1 => 30.,
                2 => 40.,
                _ => 50.,
            },
        );
        close(v[&AGLAEA_LAYERS.into()], if stars == 3 { 2. } else { 1. });
        close(v[&AGLAEA_SPEED_STACKS.into()], 1.);
        close(
            state(&r, UnitId(1)).dynamic_values[&AGLAEA_THREAD.into()],
            1.,
        );
        close(
            state(&r, UnitId(2)).dynamic_values[&AGLAEA_THREAD.into()],
            0.,
        );
        let atk = 100. + 100. * 7.2 + 35. * 3.6;
        let splash = atk * 0.81 * 2. * scale * (1. + extra);
        let secondary = state(&r, UnitId(1)).hp.max(state(&r, UnitId(2)).hp);
        close(secondary, 1_000_000. - splash);
    }
}

#[test]
fn eidolon_two_counts_ultimate_and_joint_once_each_even_on_two_targets() {
    let mut s = base(350., 2, 2);
    s.max_actions = 2;
    for foe in &mut s.waves[0] {
        foe.stats.defense = 210.;
    }
    let r = simulate(&s, 42).unwrap();
    // 等级 1 的防御区分子为 210，两次行动共无视 28%，副目标没有一魂易伤。
    let secondary = state(&r, UnitId(1)).hp.max(state(&r, UnitId(2)).hp);
    close(secondary, 100_000. - 946. * 0.81 * 2. / 1.72);
}

#[test]
fn technique_summons_before_the_first_turn_and_the_sprite_spends_no_skill_points() {
    let mut s = fixture(190., 2);
    s.mechanics.currency_wars.clear();
    s.install_lineup(
        &[{
            let mut b = CharacterBuild::new(OWNER, 1402);
            b.technique = true;
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, OWNER).energy, 190. + 30. + 10.);
    close(state(&r, UnitId(3)).speed, 35. + 52.8);
    assert_eq!(r.ally_skill_points, 2);
    close(
        state(&r, UnitId(1)).hp.max(state(&r, UnitId(2)).hp),
        100_000. - 100. - 59.4,
    );
}

#[test]
fn extra_turns_can_chain_and_let_the_player_pick_the_next_move() {
    let mut s = fixture(175., 1);
    s.max_actions = 3;
    s.install_lineup(&[war(3)], TeamBuild::default()).unwrap();
    s.allies[0].initial_energy = 175.;
    for seed in 0..64 {
        let mut b = BattleSession::new(&s, seed).unwrap();
        let mut windows = vec![];
        while let BattleStep::Decision(d) = b.advance().unwrap() {
            let id = d.id;
            if d.point == DecisionPoint::Insert {
                b.submit(id, None).unwrap();
                continue;
            }
            windows.push(d.point);
            let op = d
                .legal
                .iter()
                .find(|op| s.allies[0].actions[op.action].id == AGLAEA_BASIC)
                .unwrap()
                .clone();
            b.submit(id, Some(op)).unwrap();
        }
        if windows
            == [
                DecisionPoint::NormalTurn,
                DecisionPoint::ExtraTurn,
                DecisionPoint::ExtraTurn,
            ]
        {
            let r = b.into_result().unwrap();
            close(state(&r, OWNER).energy, 235.);
            assert_eq!(r.ally_skill_points, 5);
            close(r.elapsed_av, 100.);
            return;
        }
    }
    panic!("no chained combo in the fixed seed set");
}

#[test]
fn supreme_blocks_control_only_for_the_sprite() {
    let mut s = base(350., 0, 1);
    let lock = restrict_turn(
        &mut s,
        "snare",
        Permission::Action,
        Target::AllEnemies,
        None,
    );
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("trap", vec![lock])];
    s.max_av = 51.;
    s.max_actions = 20;
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, OWNER)
        .modifiers
        .iter()
        .any(|m| m.id == "cw/status/snare"));
    assert!(!state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == "cw/status/snare"));
}

#[test]
fn second_ultimate_restarts_the_clock_heals_and_keeps_the_existing_sprite() {
    let mut s = base(350., 0, 1);
    s.waves[0][0].stats.speed = 160.;
    s.waves[0][0].actions = vec![action("aoe", vec![damage(300., Target::AllEnemies)])];
    s.mechanics.triggers.push(Trigger {
        owner: OWNER.into(),
        subject: Some(EventId::Unit(UnitId(1))),
        action: Some("aoe".into()),
        event: BattleEvent::ActionEnd,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 350.,
            target: Target::SelfUnit,
        }],
    });
    s.max_av = 110.;
    s.max_actions = 20;
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, UnitId(2));
    assert!(sprite.alive);
    close(sprite.hp, sprite.max_hp);
    assert!(sprite.speed >= 35. + 3. * 52.8);
    assert!(state(&r, OWNER).speed > 100.);

    // 敌人在 62.5 AV 出手并为第二次终结技提供能量。重置后从这一刻重新计满 100 AV。
    s.max_actions = 100;
    s.max_av = 162.49;
    let before = simulate(&s, 42).unwrap();
    assert!(state(&before, UnitId(2)).alive);
    s.max_av = 162.51;
    let after = simulate(&s, 42).unwrap();
    assert!(!state(&after, UnitId(2)).alive);
    assert_eq!(before.actions, after.actions);
}

#[test]
fn default_currency_wars_energy_is_330_and_preserves_explicit_values() {
    for (initial, override_energy, expected) in
        [(0., None, 330.), (270., None, 270.), (270., Some(0.), 0.)]
    {
        let mut s = fixture(initial, 1);
        let mut build = war(1);
        build.initial_energy = override_energy;
        s.install_lineup(&[build], TeamBuild::default()).unwrap();
        close(s.allies[0].initial_energy, expected);
    }
}

#[test]
fn account_levels_change_damage_hp_and_both_speed_bonuses() {
    for (basic, skill, hp, sprite_speed, owner_speed, splash) in [
        (1, 1, 620., 79., 110., 90.),
        (5, 8, 1228., 87.8, 113.75, 162.),
        (6, 10, 1380., 90., 115., 180.),
    ] {
        let mut s = fixture(350., 2);
        s.mechanics.currency_wars.clear();
        s.mechanics.natural_weaknesses.clear();
        s.max_actions = 2;
        let mut b = CharacterBuild::new(OWNER, 1402);
        b.levels = SkillLevels {
            basic,
            skill,
            ultimate: skill,
            talent: skill,
            memosprite_skill: basic,
            memosprite_talent: basic,
            ..Default::default()
        };
        b.traces.b1 = false;
        s.install_lineup(&[b], TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).max_hp, hp);
        close(state(&r, UnitId(3)).speed, sprite_speed);
        close(state(&r, OWNER).speed, owner_speed);
        close(
            state(&r, UnitId(1)).hp.max(state(&r, UnitId(2)).hp),
            100_000. - splash,
        );
    }
}

#[test]
fn no_opening_energy_trace_and_no_weakness_data() {
    let mut s = fixture(0., 1);
    s.mechanics.currency_wars.clear();
    s.mechanics.natural_weaknesses.clear();
    s.ally_skill_points.initial = 0;
    s.install_lineup(
        &[{
            let mut b = CharacterBuild::new(OWNER, 1402);
            b.traces = Traces {
                b3: false,
                ..Default::default()
            };
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    close(state(&simulate(&s, 42).unwrap(), OWNER).energy, 20.);
}

#[test]
fn thunder_toughness_is_twenty_on_center_and_ten_on_splash_for_the_whole_pair() {
    let mut s = fixture(350., 2);
    s.mechanics.currency_wars.clear();
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, 50.);
        s.mechanics.max_toughness.insert(foe.id, 50.);
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, vec![Element::Thunder]);
    }
    s.max_actions = 2;
    s.install_lineup(
        &[{
            let mut b = CharacterBuild::new(OWNER, 1402);
            b.break_damage = Some(BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            });
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).toughness, 30.);
    close(state(&r, UnitId(2)).toughness, 40.);
}

#[test]
fn jades_contract_charges_aglaea_once_and_never_charges_the_partner() {
    let mut jade = unit(UnitId(1), 1.);
    jade.actions.clear();
    jade.max_energy = 140.;
    let mut s = fixture_with_ally(350., 2, Some((jade, BattleRow::Back)));
    s.mechanics.currency_wars[1] = CurrencyWarsPanel {
        row: BattleRow::Back,
        ..Default::default()
    };
    let mut q = s.mechanics.element_profiles[&OWNER].clone();
    q.damage_bonus = [(Element::Quantum, 0.)].into();
    s.mechanics.element_profiles.insert(UnitId(1), q);
    for foe in &s.waves[0] {
        s.mechanics
            .element_profiles
            .get_mut(&foe.id)
            .unwrap()
            .resistance
            .insert(Element::Quantum, 0.);
    }
    s.install_lineup(
        &[
            CharacterBuild::new(OWNER, 140202),
            CharacterBuild::new(UnitId(1), 131402),
        ],
        TeamBuild::default(),
    )
    .unwrap();
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, OWNER).hp, 980.);
    close(state(&r, UnitId(4)).hp, 1228.);
}

#[test]
fn invalid_account_levels_do_not_partially_install_a_sprite() {
    for levels in [
        SkillLevels {
            basic: 0,
            ..Default::default()
        },
        SkillLevels {
            skill: 11,
            ..Default::default()
        },
        SkillLevels {
            memosprite_talent: 7,
            ..Default::default()
        },
    ] {
        let mut s = fixture(175., 1);
        let mut build = CharacterBuild::new(OWNER, 140202);
        build.levels = levels;
        assert!(s.install_lineup(&[build], TeamBuild::default()).is_err());
        assert!(s.mechanics.memosprites.is_empty());
        assert!(s.mechanics.characters.links.is_empty());
    }
}

#[test]
fn invalid_saved_aglaea_configuration_fails_before_any_action() {
    let mut s = base(175., 0, 1);
    let LinkBuild::Weaver(build, _) = s.mechanics.characters.links.get_mut(&OWNER).unwrap();
    build.basic_level = 0;
    assert!(BattleSession::new(&s, 42).is_err());
    let mut s = base(175., 0, 1);
    s.mechanics.memosprites.clear();
    assert!(BattleSession::new(&s, 42).is_err());
}

#[test]
fn skill_heals_a_wounded_existing_sprite_without_resetting_its_action() {
    let mut s = base(175., 0, 1);
    // 100 AV 战技、普攻、衣匠。150 AV 敌人群攻，200 AV 再施战技。
    s.waves[0][0].stats.speed = 10000. / 150.;
    s.waves[0][0].actions = vec![action("aoe", vec![damage(800., Target::AllEnemies)])];
    s.max_actions = 20;
    s.max_av = 201.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 1228. - 800. + 1228. * 0.4375);
    close(state(&r, OWNER).hp, 200.);
    assert_eq!(r.ally_skill_points, 1);
    assert_eq!(r.actions, 5);
}

#[cfg(feature = "diagnostics")]
#[test]
fn saved_currency_wars_scene_preserves_actions_and_seeded_results() {
    use battle_core::diagnostics::ScenarioFile;
    let mut s = fixture(350., 2);
    s.max_actions = 5;
    s.install_lineup(
        &[{
            let mut b = war(1);
            b.eidolons = 2;
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let r = simulate(&s, 123).unwrap();
    let saved = simulate(&file.battle, 123).unwrap();
    close(r.elapsed_av, saved.elapsed_av);
    assert_eq!(r.units.len(), saved.units.len());
    let sprite = UnitId(3);
    let resummoned = r.units.iter().map(|u| u.id).filter(|&id| id > sprite);
    for id in [OWNER, sprite, UnitId(1), UnitId(2)]
        .into_iter()
        .chain(resummoned)
    {
        let a = state(&r, id);
        let b = state(&saved, id);
        close(a.hp, b.hp);
        close(a.energy, b.energy);
        assert_eq!(a.dynamic_values, b.dynamic_values);
    }
}
#[test]
fn restore_compares_sprite_hp_against_the_best_live_basic() {
    // 受击 380 时衣匠为 848/1228，预检约 37.56 分。敌人接近满血时普攻约 30.6 分，
    // 雷弱点、已击破各增加 15 分，低于两成血的普通敌人未击破时普攻可达 80 分。
    for (hit, foe_hp, weak, broken, points) in [
        (350., 100_000., false, false, 3),
        (380., 100_000., false, false, 1),
        (380., 100_000., true, false, 3),
        (380., 100_000., false, true, 3),
        (380., 10_000., false, false, 3),
        (600., 100_000., false, true, 1),
        (630., 100_000., false, true, 1),
    ] {
        let mut s = base(175., 0, 1);
        s.waves[0][0].initial_hp = foe_hp;
        s.waves[0][0].stats.toughness_broken = broken;
        if weak {
            s.mechanics
                .natural_weaknesses
                .insert(UnitId(1), vec![Element::Thunder]);
        }
        s.waves[0][0].stats.speed = 10000. / 150.;
        s.waves[0][0].actions = vec![action("aoe", vec![damage(hit, Target::AllEnemies)])];
        s.max_actions = 20;
        s.max_av = 201.;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            r.ally_skill_points, points,
            "{hit}, {foe_hp}, weak {weak}, broken {broken}"
        );
    }
}

#[test]
fn summon_obeys_reserves_and_manual_skill_can_still_summon() {
    let mut s = fixture_with_ally(175., 1, Some((unit(UnitId(1), 1.), BattleRow::Front)));
    s.mechanics
        .auto_profiles
        .entry(UnitId(1))
        .or_default()
        .tags
        .insert(AutoTag::AdvancedReserve);
    s.install_lineup_with_fixed_allies(&[CharacterBuild::new(OWNER, 1402)], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 3);
    let manual = super::play(&s, &[(0, ActionKind::Skill, None)]);
    assert_eq!(manual.ally_skill_points, 1);
}

fn marked_enemy(r: &BattleResult, count: usize) -> usize {
    let ids = (1..=count)
        .filter(|&i| state(r, UnitId(i)).dynamic_values[&AGLAEA_THREAD.into()] == 1.)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    ids[0]
}

#[test]
fn enhanced_basic_can_move_an_edge_mark_and_prefers_a_mark_among_equal_centers() {
    for id in [1402, 140202] {
        let mut s = fixture(350., 4);
        if id == 1402 {
            s.mechanics.currency_wars.clear();
        }
        let mut b = CharacterBuild::new(OWNER, id);
        b.technique = true;
        s.install_lineup(&[b], TeamBuild::default()).unwrap();
        let mut seen = [false; 4];
        for seed in 0..32 {
            s.max_actions = 1;
            let start = marked_enemy(&simulate(&s, seed).unwrap(), 4);
            seen[start - 1] = true;
            s.max_actions = 2;
            let auto = simulate(&s, seed).unwrap();
            let after = marked_enemy(&auto, 4);
            // 两个中心各有 70 邻位分。边位加上原标记也只有 7 + 20。
            assert_eq!(
                after,
                if start == 3 { 3 } else { 2 },
                "{id} seed {seed}, start {start}"
            );
        }
        assert!(seen.into_iter().all(|b| b));
    }
}

#[test]
fn garmentmaker_follows_a_living_mark_then_scores_neighbors_when_it_dies() {
    for hp in [10., 10_000.] {
        let mut s = base(0., 0, 4);
        s.max_actions = 3;
        s.waves[0][0].initial_hp = hp;
        let r = simulate(&s, 42).unwrap();
        if hp == 10. {
            // 首次普攻击杀边位。剩余三个位置中选中间的 3 号并扩散到 2、4 号。
            assert!(!state(&r, UnitId(1)).alive);
            assert!(state(&r, UnitId(3)).hp < state(&r, UnitId(2)).hp);
            close(state(&r, UnitId(2)).hp, state(&r, UnitId(4)).hp);
        } else {
            assert_eq!(marked_enemy(&r, 4), 1);
            assert!(state(&r, UnitId(2)).hp < 100_000.);
            close(state(&r, UnitId(3)).hp, 100_000.);
        }
    }
}

#[test]
fn garmentmaker_prefers_the_player_specified_group_over_a_high_priority_center() {
    let mut s = fixture(190., 3);
    s.mechanics.currency_wars.clear();
    s.waves[0][1].initial_hp = 90_000.;
    let mut priority = damage_mark(&mut s, "center_priority", 0.);
    if let Effect::AddModifier { target, .. } = &mut priority {
        *target = Target::EnemyLowestHp;
    }
    s.mechanics
        .auto_target_priorities
        .insert("center_priority".into(), AutoTargetPriority::Higher);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![priority],
    ));
    let mut b = CharacterBuild::new(OWNER, 1402);
    b.technique = true;
    s.install_lineup(&[b], TeamBuild::default()).unwrap();
    let mut edges = 0;
    for seed in 0..12 {
        let result = simulate(&s, seed).unwrap();
        let mark = marked_enemy(&result, 3);
        if mark != 2 {
            edges += 1;
            // 秘技已命中全体。衣匠追击边位时，另一侧边位只受秘技伤害。
            close(state(&result, UnitId(4 - mark)).hp, 99_900.);
        }
    }
    assert!(edges > 0);
}

#[test]
fn garmentmaker_counts_available_neighbors_across_an_empty_slot() {
    let mut s = base(0., 0, 4);
    s.max_actions = 3;
    // 两成生命以下的普攻分相同。让 1 号超过两成，确保 2 号单独取得最高分。
    s.waves[0][0].initial_hp = 30_000.;
    s.waves[0][1].initial_hp = 10.;
    let r = simulate(&s, 42).unwrap();
    // 主人击杀 2 号，1 号成为孤立目标。衣匠选择相邻的 3、4 号。
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(1)).hp, 30_000.);
    assert!(state(&r, UnitId(3)).hp < state(&r, UnitId(4)).hp);
    assert!(state(&r, UnitId(4)).hp < 100_000.);
}

#[test]
fn only_a_wounded_roster_member_triggers_the_team_healing_reserve() {
    use BattleRow::Front;
    let jade = UnitId(1);
    let healer = UnitId(2);
    let sprite = UnitId(4);
    for (hp, points) in [(1000., 0), (490., 2)] {
        let mut owner = unit(OWNER, 10.);
        owner.max_energy = 350.;
        let mut ally = unit(jade, 300.);
        ally.max_energy = 140.;
        let mut s = quantum_scene(
            vec![(owner, Front), (ally, Front), (unit(healer, 1.), Front)],
            1,
        );
        s.ally_skill_points.initial = 1;
        s.allies[healer.index()].initial_hp = hp;
        s.max_actions = 2;
        s.mechanics.base_speed.insert(OWNER, 10.);
        s.mechanics
            .element_profiles
            .get_mut(&OWNER)
            .unwrap()
            .damage_bonus
            .insert(Element::Thunder, 0.);
        s.mechanics
            .element_profiles
            .get_mut(&UnitId(3))
            .unwrap()
            .resistance
            .insert(Element::Thunder, 0.);
        s.mechanics
            .auto_profiles
            .entry(healer)
            .or_default()
            .tags
            .insert(AutoTag::HealingSkill);
        let mut b = super::build_at(OWNER, 1402, Some(0.));
        b.technique = true;
        s.install_lineup_with_fixed_allies(
            &[b, super::build_at(jade, 131402, Some(0.))],
            TeamBuild::default(),
        )
        .unwrap();
        // 衣匠在 0 AV 行动。翡翠选招前令衣匠降至残血，对照是否有原阵容角色也低于一半。
        let mut lower = Trigger::new(
            OWNER,
            BattleEvent::TurnStart,
            vec![Effect::SetMemospriteHp {
                amount: battle_core::expression::Expression::Constant { value: 10. },
                target: Target::OwnedMemosprite,
            }],
        );
        lower.subject = Some(EventId::Unit(jade));
        s.mechanics.register_trigger(lower);
        let result = simulate(&s, 42).unwrap();
        close(state(&result, sprite).hp, 10.);
        assert_eq!(result.ally_skill_points, points);
    }
}

#[test]
fn manual_joint_attack_and_summon_do_not_require_auto_target_scores() {
    for energy in [0., 350.] {
        let mut s = base(energy, 0, 3);
        s.max_actions = 2;
        let first = if energy == 0. {
            ActionKind::Skill
        } else {
            ActionKind::Ultimate
        };
        let commands = [(0, first, None), (0, ActionKind::Basic, Some(UnitId(3)))];
        let before = super::play(&s, &commands);
        // 保留登记的治疗曲线及全部角色状态，单独去除自动选敌分。
        s.mechanics.break_blast_targets.clear();
        s.mechanics.auto_profiles.clear();
        let after = super::play(&s, &commands);
        assert_eq!(before.actions, after.actions);
        close(before.elapsed_av, after.elapsed_av);
        assert_eq!(before.ally_skill_points, after.ally_skill_points);
        for i in 0..=4 {
            close(state(&before, UnitId(i)).hp, state(&after, UnitId(i)).hp);
        }
        assert_eq!(marked_enemy(&before, 3), 3);
        assert_eq!(marked_enemy(&after, 3), 3);
    }
}

#[test]
fn garmentmaker_inherits_the_final_team_bonus_in_either_field_order() {
    use BattleRow::{Back, Front};
    let mut results = Vec::new();
    for owner_first in [true, false] {
        let (weaver, luo) = if owner_first {
            (UnitId(0), UnitId(1))
        } else {
            (UnitId(1), UnitId(0))
        };
        let mut units = vec![(unit(weaver, 100.), Front), (unit(luo, 1.), Back)];
        if !owner_first {
            units.reverse();
        }
        let mut s = quantum_scene(units, 2);
        let mut aglaea = CharacterBuild::new(weaver, 140202);
        aglaea.technique = true;
        aglaea.initial_energy = Some(0.);
        let mut luo = CharacterBuild::new(luo, 120302);
        luo.eidolons = 3;
        s.install_lineup(&[aglaea, luo], TeamBuild::default())
            .unwrap();
        let i = weaver.index();
        let panel = s.mechanics.memosprites[0].currency_wars.as_ref().unwrap();
        close(s.mechanics.currency_wars[i].independent_multiplier, 1.03);
        close(panel.independent_multiplier, 1.03);
        assert_eq!(panel.row, Front);
        let r = simulate(&s, 42).unwrap();
        let loss = super::enemy_loss(&r, 0) + super::enemy_loss(&r, 1);
        assert!(loss > 0.);
        results.push(loss);
    }
    close(results[0], results[1]);
}

#[test]
fn an_unrelated_value_cannot_grant_cyrenes_speed_stacks() {
    for value in [0., 1., 2.] {
        let mut s = base(0., 0, 1);
        s.waves[0][0].stats.speed = 500.;
        s.mechanics
            .dynamic_values
            .entry(OWNER)
            .or_default()
            .insert("cyrene.weave".into(), value);
        let r = simulate(&s, 42).unwrap();
        let values = &state(&r, OWNER).dynamic_values;
        close(values[&AGLAEA_SPEED_STACKS.into()], 0.);
    }
}

#[test]
fn mixed_lineup_forms_prepare_both_garmentmakers_in_either_order() {
    for base_first in [true, false] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.), unit(UnitId(1), 110.)],
            vec![vec![unit(UnitId(2), 1.)]],
        );
        s.max_actions = 1;
        for u in &mut s.allies {
            u.max_energy = 350.;
            u.actions.clear();
        }
        let mut builds = [
            CharacterBuild::new(UnitId(0), 1402),
            CharacterBuild::new(UnitId(1), 140202),
        ];
        if !base_first {
            builds.reverse();
        }
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        simulate(&s, 42).unwrap();
        assert_eq!(s.mechanics.memosprites.len(), 2);
        for sprite in &s.mechanics.memosprites {
            let i = s
                .allies
                .iter()
                .position(|unit| unit.id == sprite.owner)
                .unwrap();
            let panel = sprite.currency_wars.as_ref().unwrap();
            close(panel.front.base, s.mechanics.currency_wars[i].front.base);
            assert_eq!(panel.row, BattleRow::Front);
        }
    }
}

fn opening_field_scene(panel: f64, energy: f64, reverse: bool, observe: bool) -> Scenario {
    use BattleRow::{Back, Front};
    let (weaver, yao) = if reverse {
        (UnitId(1), UnitId(0))
    } else {
        (UnitId(0), UnitId(1))
    };
    let mut lineup = vec![(unit(weaver, panel), Front), (unit(yao, 1.), Back)];
    if reverse {
        lineup.reverse();
    }
    let mut s = super::elation_scene(lineup, 1, false);
    s.mechanics.base_speed.insert(weaver, 100.);
    let mut owner = CharacterBuild::new(weaver, 140202);
    owner.technique = true;
    owner.initial_energy = Some(energy);
    let mut yao = CharacterBuild::new(yao, 150202);
    yao.eidolons = 2;
    s.install_lineup(&[owner, yao], super::elation_team(1.))
        .unwrap();

    if observe {
        s.mechanics.triggers.push(Trigger {
            owner: weaver.into(),
            event: BattleEvent::EnergyGained,
            subject: Some(weaver.into()),
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects: vec![Effect::SetDynamicValue {
                key: "recorded_energy".into(),
                target: Target::SelfUnit,
                value: battle_core::expression::Expression::TargetEnergy {
                    target: Target::SelfUnit,
                },
            }],
        });
    }
    s
}

fn opening_field_speeds(s: &Scenario, weaver: UnitId) -> (f64, f64) {
    let mut session = BattleSession::new(s, 42).unwrap();
    let BattleStep::Decision(first) = session.advance().unwrap() else {
        panic!("missing opening decision")
    };
    let read_speed = |id| {
        first
            .observation
            .units
            .iter()
            .find(|u| u.id == id)
            .unwrap()
            .speed
    };

    (read_speed(weaver), read_speed(UnitId(3)))
}

#[test]
fn opening_garmentmaker_inherits_the_active_backline_field_speed_once() {
    for panel in [100., 160.] {
        for energy in [0., 350.] {
            for reverse in [false, true] {
                for observe in [false, true] {
                    let s = opening_field_scene(panel, energy, reverse, observe);
                    let (owner, sprite) = opening_field_speeds(&s, UnitId(usize::from(reverse)));
                    // 主人白值 100，衣匠白值 35。二魂爻光给两者各加一次速度。
                    close(owner, panel + 100. * 0.12);
                    close(sprite, panel * 0.35 + 35. * 0.12);
                }
            }
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn stored_garmentmaker_scenes_preserve_inherited_and_custom_base_speeds() {
    let mut s = opening_field_scene(160., 0., false, true);
    close(s.mechanics.base_speed[&UnitId(3)], 35.);
    for (base, expected) in [(35., 60.2), (50., 62.)] {
        s.mechanics.base_speed.insert(UnitId(3), base);
        let bytes = serde_json::to_vec(&s).unwrap();
        let decoded: Scenario = serde_json::from_slice(&bytes).unwrap();
        let file = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
        for input in [&decoded, &file.battle] {
            close(input.mechanics.base_speed[&UnitId(3)], base);
            let (owner, sprite) = opening_field_speeds(input, OWNER);
            close(owner, 172.);
            close(sprite, expected);
        }
    }
}

#[test]
fn linked_opening_is_rejected_without_its_owner_rule() {
    let mut s = fixture(20., 1);
    s.mechanics.register_trigger_at(
        -80,
        Trigger::new(
            OWNER,
            BattleEvent::BattleStart,
            vec![Effect::Linked {
                event: LinkSignal::OpeningEnergy,
            }],
        ),
    );
    assert!(BattleSession::new(&s, 42).is_err());
}

#[test]
fn mixed_pair_openings_and_projections_stay_with_their_owner() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 110.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_av = 1.;
    for u in &mut s.allies {
        u.max_energy = 350.;
        u.initial_energy = 20.;
        u.actions.clear();
    }
    let mut base = CharacterBuild::new(UnitId(0), 1402);
    base.technique = true;
    let mut war = CharacterBuild::new(UnitId(1), 140202);
    war.traces.b3 = false;
    s.install_lineup(&[base, war], TeamBuild::default())
        .unwrap();
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).energy, 215.);
    close(state(&result, UnitId(1)).energy, 20.);
    assert!(!state(&result, UnitId(0))
        .dynamic_values
        .contains_key(&AGLAEA_EDGE.into()));
    assert!(state(&result, UnitId(1))
        .dynamic_values
        .contains_key(&AGLAEA_EDGE.into()));
    assert!(state(&result, UnitId(3)).hp > 0.);
}

#[test]
fn unrelated_sprite_and_its_owner_do_not_inherit_weaving_rules() {
    use BattleRow::Front;
    for reverse in [false, true] {
        let (weaver, healer_id, weaver_sprite) = if reverse {
            (UnitId(1), UnitId(0), UnitId(4))
        } else {
            (UnitId(0), UnitId(1), UnitId(3))
        };
        let mut units = vec![(unit(weaver, 100.), Front), (unit(healer_id, 140.), Front)];
        if reverse {
            units.reverse();
        }
        let mut s = quantum_scene(units, 1);
        for p in s.mechanics.element_profiles.values_mut() {
            p.damage_bonus.insert(Element::Wind, 0.);
            p.resistance.insert(Element::Wind, 0.);
        }
        let mut b = CharacterBuild::new(weaver, 140202);
        b.technique = true;
        let mut healer = CharacterBuild::new(healer_id, 140902);
        healer.initial_energy = Some(140.);
        s.install_lineup(&[b, healer], TeamBuild::default())
            .unwrap();
        // 风堇以终结技召唤小伊，在衣匠首次倒计时到期前观测。
        s.max_av = 90.;
        s.max_actions = 20;
        let other = s
            .mechanics
            .memosprites
            .iter()
            .find(|m| m.owner == healer_id)
            .unwrap()
            .unit
            .id;
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, weaver_sprite)
            .dynamic_values
            .contains_key(&AGLAEA_SPEED_STACKS.into()));
        for id in [healer_id, other] {
            let u = state(&r, id);
            assert!(u.hp > 0.);
            for k in [AGLAEA_SPEED_STACKS, AGLAEA_EDGE, AGLAEA_LAYERS] {
                assert!(!u.dynamic_values.contains_key(&k.into()));
            }
        }
    }
}

#[test]
fn back_row_war_form_contributes_only_to_the_roster() {
    let mut s = fixture(175., 1);
    s.mechanics.currency_wars[0].row = BattleRow::Back;
    let mut b = war(1);
    b.technique = true;
    s.install_lineup(&[b], TeamBuild::default()).unwrap();
    assert!(s.mechanics.roster_only.contains(&0));
    assert!(s.mechanics.memosprites.is_empty());
    assert!(s.mechanics.characters.links.is_empty());
}

#[test]
fn v48_joint_target_is_local_to_each_fork_and_old_names_remain_readable() {
    for id in [1402, 140202] {
        let mut s = fixture(350., 3);
        if id == 1402 {
            s.mechanics.currency_wars.clear();
        }
        s.max_actions = 2;
        s.install_lineup(&[CharacterBuild::new(OWNER, id)], TeamBuild::default())
            .unwrap();
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let ult = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].id == "aglaea.ultimate")
            .unwrap()
            .clone();
        session.submit(d.id, Some(ult)).unwrap();
        let d = super::next_decision(&mut session);
        assert_eq!(d.legal.len(), 1);
        assert_eq!(
            s.allies[0].actions[d.legal[0].action].id,
            "aglaea.enhanced_basic"
        );
        let other = session.fork().unwrap();
        let attack =
            |fork, target| super::play_steps(&s, fork, &[(0, ActionKind::Basic, Some(target))]);
        let left = attack(session, UnitId(1));
        let right = attack(other, UnitId(3));
        for (r, marked, untouched) in [
            (&left, UnitId(1), UnitId(3)),
            (&right, UnitId(3), UnitId(1)),
        ] {
            close(state(r, marked).dynamic_values[&"aglaea.thread".into()], 1.);
            close(
                state(r, untouched).dynamic_values[&"aglaea.thread".into()],
                0.,
            );
            close(state(r, untouched).hp, 100000.);
            close(
                state(r, OWNER).dynamic_values[&"aglaea.speed_stacks".into()],
                1.,
            );
            if id == 140202 {
                close(state(r, OWNER).dynamic_values[&"aglaea.edge".into()], 30.);
                close(state(r, OWNER).dynamic_values[&"aglaea.layers".into()], 1.);
            } else {
                assert!(!state(r, OWNER)
                    .dynamic_values
                    .contains_key(&"aglaea.edge".into()));
            }
        }
    }
}

#[test]
fn v48_war_and_base_ranks_keep_owner_and_sprite_state_after_replay() {
    for id in [1402, 140202] {
        for rank in 0..=6 {
            let mut s = fixture(350., 3);
            if id == 1402 {
                s.mechanics.currency_wars.clear();
            }
            s.max_actions = 12;
            for enemy in &mut s.waves[0] {
                enemy.stats.max_hp = 1e9;
                enemy.initial_hp = 1e9;
            }
            let mut b = CharacterBuild::new(OWNER, id);
            b.eidolons = rank;
            if id == 140202 {
                b.stars = 1 + rank % 3;
            }
            s.install_lineup(&[b], TeamBuild::default()).unwrap();
            let r = simulate(&s, 42).unwrap();
            #[cfg(feature = "diagnostics")]
            let s: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            let again = simulate(&s, 42).unwrap();
            assert_eq!(r.actions, 12);
            assert!(state(&r, UnitId(1)).hp < 1e9);
            assert_eq!(r.units.len(), again.units.len());
            let sprite = UnitId(4);
            let resummoned = r.units.iter().map(|u| u.id).filter(|&id| id > sprite);
            for unit in [OWNER, sprite, UnitId(1), UnitId(2), UnitId(3)]
                .into_iter()
                .chain(resummoned)
            {
                let (a, b) = (state(&r, unit), state(&again, unit));
                close(a.hp, b.hp);
                close(a.energy, b.energy);
                assert_eq!(a.dynamic_values, b.dynamic_values);
            }
        }
    }
}

#[test]
fn garmentmaker_retargets_after_the_marked_enemy_dies() {
    for queued in [true, false] {
        let mut s = base(0., 0, 2);
        s.max_actions = 5;
        s.waves[0][0].initial_hp = 10.;
        if queued {
            s.mechanics.queue_capacity = Some(1);
        } else {
            let next = s.waves[0].pop().unwrap();
            s.waves.push(vec![next]);
        }
        let auto = simulate(&s, 42).unwrap();
        assert!(!state(&auto, UnitId(1)).alive);
        close(state(&auto, UnitId(2)).hp, 100_000. - 330.);

        for explicit in [false, true] {
            let mut session = BattleSession::new(&s, 42).unwrap();
            let mut turns = [None, Some(UnitId(1)), Some(UnitId(2)), Some(UnitId(2))].into_iter();
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                let id = d.id;
                if d.point == DecisionPoint::Insert {
                    session.submit(id, None).unwrap();
                    continue;
                }
                let target = turns.next().unwrap();
                let kind = if target.is_none() {
                    ActionKind::Skill
                } else {
                    ActionKind::Basic
                };
                let op = d
                    .legal
                    .iter()
                    .find(|op| {
                        d.observation.units[op.actor].id == OWNER
                            && s.allies[0].actions[op.action].kind == kind
                    })
                    .unwrap()
                    .clone();
                if let Some(enemy) = target {
                    assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [enemy]);
                    if explicit {
                        session.submit_targeted(id, op, enemy).unwrap();
                        continue;
                    }
                }
                session.submit(id, Some(op)).unwrap();
            }
            assert_eq!(turns.len(), 0);
            let r = session.into_result().unwrap();
            close(state(&r, UnitId(2)).hp, state(&auto, UnitId(2)).hp);
        }
    }
}
