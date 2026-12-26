//! 入场转化先决定留场成员，再按最终实例登记规则与装备。
use crate::common::*;
use battle_core::{
    content::*,
    elements::ElementProfile,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};

fn party(rows: &[BattleRow]) -> Scenario {
    let allies = (0..rows.len()).map(|i| unit(UnitId(i), 100.)).collect();
    let mut s = scenario(allies, vec![vec![unit(UnitId(rows.len()), 1.)]]);
    s.max_actions = 1;
    s.mechanics.currency_wars = rows
        .iter()
        .map(|&row| CurrencyWarsPanel {
            row,
            ..Default::default()
        })
        .collect();
    s
}

fn converting() -> [CharacterBuild; 2] {
    [
        CharacterBuild::new(UnitId(1), 140802),
        CharacterBuild::new(UnitId(0), 122002),
    ]
}

#[test]
fn removed_owner_cannot_block_reinstalling_equipment_on_the_same_slot() {
    for add in [
        Scenario::add_light_speed_propeller,
        Scenario::add_anti_gravity_boots,
    ] {
        let mut s = party(&[Front, Front]);
        s.mechanics.base_speed = [(UnitId(0), 90.), (UnitId(1), 100.)].into();
        let mut clean = s.clone();
        add(&mut s, UnitId(0)).unwrap();
        for scene in [&mut s, &mut clean] {
            let mut slots = Vec::new();
            scene
                .install_lineup_with_equipment(
                    &converting(),
                    TeamBuild::default(),
                    |scene, i, old| {
                        slots.push((i, old));
                        add(scene, scene.allies[i].id)
                    },
                )
                .unwrap();
            assert_eq!(slots, [(0, 1)]);
        }
        assert_eq!(
            format!("{:?}", s.mechanics.modifier_definitions),
            format!("{:?}", clean.mechanics.modifier_definitions)
        );
        let result = simulate(&s, 42).unwrap();
        let control = simulate(&clean, 42).unwrap();
        let hero = state(&result, UnitId(0));
        close(hero.speed, state(&control, UnitId(0)).speed);
        let items: Vec<_> = hero
            .modifiers
            .iter()
            .filter(|m| m.id.starts_with("cw/items-"))
            .collect();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].source, EventId::Unit(UnitId(0)));
        assert_eq!(items[0].stacks, 1);
    }
}

#[test]
fn last_removed_performer_leaves_the_shared_settings_for_new_performers() {
    for convert in [false, true] {
        let mut s = party(&[Front, if convert { Front } else { Back }, Back]);
        s.mechanics.aha_moment = Some(AhaMoment {
            speed: 110.,
            base_damage: 100.,
            bonus_source: Some(UnitId(1)),
            performers: vec![AhaPerformer {
                owner: UnitId(1),
                number: 2,
                action: "aventurine_sp/elation".into(),
                promoted_action: None,
            }],
            ..Default::default()
        });
        let mut lineup = vec![
            CharacterBuild::new(UnitId(2), 150202),
            CharacterBuild::new(UnitId(1), 151302),
        ];
        if convert {
            lineup.push(CharacterBuild::new(UnitId(0), 140802));
        }
        s.install_lineup_with_fixed_allies(&lineup, TeamBuild::default())
            .unwrap();
        let moment = s.mechanics.aha_moment.as_ref().unwrap();
        close(moment.speed, 110.);
        assert_eq!(moment.bonus_source, None);
        assert_eq!(moment.performers.len(), 1);
        assert_eq!(
            moment.performers[0].owner,
            if convert { UnitId(1) } else { UnitId(2) }
        );
        assert_eq!(moment.performers[0].action, "yao_guang/elation");
        simulate(&s, 42).unwrap();
    }
}

#[test]
fn losing_the_only_fleet_member_rolls_back_and_allows_retry() {
    let mut s = party(&[Front, Front]);
    s.mechanics.starskiff = Some(Starskiff {
        id: "fleet".into(),
        stats: unit(UnitId(0), 1.).stats,
        element_profile: ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        },
        members: vec![UnitId(0)],
        fire_base_damage: 1.,
        trait_level: 1,
        true_damage_ratio: 0.,
    });
    let error = super::super::rejected_install(&mut s, |s| {
        s.install_lineup(&converting(), TeamBuild::default())
    });
    assert!(error.contains("starskiff"), "{error}");
    s.mechanics
        .starskiff
        .as_mut()
        .unwrap()
        .members
        .push(UnitId(1));
    s.install_lineup(&converting(), TeamBuild::default())
        .unwrap();
    assert_eq!(s.mechanics.starskiff.as_ref().unwrap().members, [UnitId(0)]);
    simulate(&s, 42).unwrap();
}

#[test]
fn preassigned_memosprite_can_receive_explicit_speed_before_installation() {
    let mut s = party(&[Front, Back]);
    s.allies[0].stats.speed = 160.;
    s.allies[1].stats.speed = 1.;
    let mut aglaea = CharacterBuild::new(UnitId(0), 140202);
    aglaea.technique = true;
    aglaea.initial_energy = Some(0.);
    let mut yao = CharacterBuild::new(UnitId(1), 150202);
    yao.eidolons = 2;
    let team = TeamBuild {
        moment: Some(AhaMoment {
            speed: 1.,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    };
    s.mechanics.base_speed = [(UnitId(0), 100.), (UnitId(3), 50.)].into();
    s.install_lineup(&[aglaea, yao], team).unwrap();
    close(s.mechanics.base_speed[&UnitId(3)], 50.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected an opening decision")
    };
    let sprite = d
        .observation
        .units
        .iter()
        .find(|u| u.id == UnitId(3))
        .unwrap();
    close(sprite.speed, 62.);
}

#[test]
fn fixed_assist_rejects_enemies_and_duplicate_partners_in_the_installation_transaction() {
    let mut s = party(&[Front, Front, Back]);
    let helper = UnitId(2);
    s.allies[2].actions.push(Action {
        kind: ActionKind::Skill,
        ..action("assist", vec![damage(10., Target::AllEnemies)])
    });
    s.mechanics.assist_skills.insert(
        helper,
        AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            flag_turns: "flags".into(),
            self_use: "self".into(),
            partner_index: "which".into(),
            user_energy: 4.,
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert(helper, [("charges".into(), 1.)].into());
    let install =
        |s: &mut Scenario| s.install_lineup_with_fixed_allies(&converting(), TeamBuild::default());
    for ids in [vec![UnitId(1), UnitId(1)], vec![UnitId(3)]] {
        s.mechanics.assist_skills.get_mut(&helper).unwrap().partners = ids;
        let error = super::super::rejected_install(&mut s, install);
        assert!(error.contains("partner"), "{error}");
    }
    s.mechanics.assist_skills.get_mut(&helper).unwrap().partners = vec![UnitId(1)];
    install(&mut s).unwrap();
    assert_eq!(s.mechanics.assist_skills[&UnitId(1)].partners, [UnitId(0)]);
    simulate(&s, 42).unwrap();
}

#[test]
fn converted_lineup_rebinds_existing_performance_and_keeps_energy_on_its_owner() {
    let mut s = party(&[Front, Front, Back]);
    let previous = UnitId(2);
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        bonus_source: Some(previous),
        performers: vec![AhaPerformer {
            owner: previous,
            number: 146,
            action: "evanescia/elation".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    let [hero, converted] = converting();
    let mut eve = CharacterBuild::new(previous, 150502);
    eve.initial_energy = Some(0.);
    s.install_lineup(&[eve, converted, hero], TeamBuild::default())
        .unwrap();
    let moment = s.mechanics.aha_moment.as_ref().unwrap();
    assert_eq!(moment.bonus_source, Some(UnitId(1)));
    assert_eq!(moment.performers.len(), 1);
    assert_eq!(moment.performers[0].owner, UnitId(1));
    assert_eq!(s.waves[0][0].id, previous);
    let result = simulate(&s, 42).unwrap();
    let key = "evanescia/charge".into();
    assert!(state(&result, UnitId(1)).dynamic_values[&key] >= 20.);
    assert!(!state(&result, previous).dynamic_values.contains_key(&key));
}
