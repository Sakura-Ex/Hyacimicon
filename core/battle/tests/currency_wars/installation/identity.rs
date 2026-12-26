//! 参战资格、预设引用与装备按各自持有者安装。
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

fn phainon_team() -> [CharacterBuild; 2] {
    [
        CharacterBuild::new(UnitId(1), 140802),
        CharacterBuild::new(UnitId(0), 122002),
    ]
}

#[test]
fn temporary_flame_keeps_equipment_on_both_allies() {
    for add in [
        Scenario::add_light_speed_propeller,
        Scenario::add_anti_gravity_boots,
    ] {
        let mut s = party(&[Front, Front]);
        s.mechanics.base_speed = [(UnitId(0), 90.), (UnitId(1), 100.)].into();
        add(&mut s, UnitId(0)).unwrap();
        s.install_lineup_with_equipment(&phainon_team(), TeamBuild::default(), |scene, i| {
            if i == 1 {
                add(scene, UnitId(i))?;
            }
            Ok(())
        })
        .unwrap();
        s.max_actions = 4;
        s.waves[0][0].stats.max_hp = 1e9;
        s.waves[0][0].initial_hp = 1e9;
        let result = simulate(&s, 42).unwrap();
        for id in [UnitId(0), UnitId(1)] {
            let items: Vec<_> = state(&result, id)
                .modifiers
                .iter()
                .filter(|m| m.id.starts_with("cw/items-"))
                .collect();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].source, EventId::Unit(id));
        }
    }
}

#[test]
fn roster_only_performer_leaves_the_shared_settings_for_new_performers() {
    let mut s = party(&[Front, Back, Back]);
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
    let lineup = vec![
        CharacterBuild::new(UnitId(2), 150202),
        CharacterBuild::new(UnitId(1), 151302),
    ];
    s.install_lineup_with_fixed_allies(&lineup, TeamBuild::default())
        .unwrap();
    let moment = s.mechanics.aha_moment.as_ref().unwrap();
    close(moment.speed, 110.);
    assert_eq!(moment.bonus_source, None);
    assert_eq!(moment.performers.len(), 1);
    assert_eq!(moment.performers[0].owner, UnitId(2));
    assert_eq!(moment.performers[0].action, "yao_guang/elation");
    simulate(&s, 42).unwrap();
}

#[test]
fn temporary_flame_keeps_the_only_fleet_member() {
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
    s.install_lineup(&phainon_team(), TeamBuild::default())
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
    let install = |s: &mut Scenario| {
        s.install_lineup_with_fixed_allies(&phainon_team(), TeamBuild::default())
    };
    for ids in [vec![UnitId(1), UnitId(1)], vec![UnitId(3)]] {
        s.mechanics.assist_skills.get_mut(&helper).unwrap().partners = ids;
        let error = super::super::rejected_install(&mut s, install);
        assert!(error.contains("partner"), "{error}");
    }
    s.mechanics.assist_skills.get_mut(&helper).unwrap().partners = vec![UnitId(1)];
    install(&mut s).unwrap();
    assert_eq!(s.mechanics.assist_skills[&helper].partners, [UnitId(1)]);
    simulate(&s, 42).unwrap();
}

#[test]
fn temporary_flame_preserves_existing_performance_and_enemy_identity() {
    let mut s = party(&[Front, Front, Back]);
    let eve_id = UnitId(2);
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        bonus_source: Some(eve_id),
        performers: vec![AhaPerformer {
            owner: eve_id,
            number: 146,
            action: "evanescia/elation".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    let [hero, fox] = phainon_team();
    let mut eve = CharacterBuild::new(eve_id, 150502);
    eve.initial_energy = Some(0.);
    s.install_lineup(&[eve, fox, hero], TeamBuild::default())
        .unwrap();
    let moment = s.mechanics.aha_moment.as_ref().unwrap();
    assert_eq!(moment.bonus_source, Some(eve_id));
    assert_eq!(moment.performers.len(), 1);
    assert_eq!(moment.performers[0].owner, eve_id);
    assert_eq!(s.waves[0][0].id, UnitId(3));
    let result = simulate(&s, 42).unwrap();
    let key = "evanescia/charge".into();
    assert!(state(&result, eve_id).dynamic_values[&key] >= 20.);
    assert!(!state(&result, UnitId(3)).dynamic_values.contains_key(&key));
}
