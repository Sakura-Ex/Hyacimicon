//! 自动选招按两招各自的合法目标比较完整分值。
use super::*;
use battle_core::{
    elements::{Element, ElementProfile},
    expression::Expression,
    modifiers::{Lifetime, Property, PropertyChange, TickUnit},
};

fn paired_turn(bonus: f64) -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.allies[0].actions = vec![
        action("basic", vec![damage(10., Target::AbilityTarget)]),
        Action {
            kind: ActionKind::Skill,
            ..action("skill", vec![damage(80., Target::AbilityTarget)])
        },
    ];
    let score = BlastScoring {
        single: SingleAttackScoring::HealthWithDotBonus,
        ..health_score([100, 0, 0])
    };
    s.mechanics.break_blast_targets.insert(
        UnitId(0),
        [("basic".into(), score), ("skill".into(), score)].into(),
    );
    let rule = AutoBlastAttack {
        attack: "basic".into(),
        by_sp: vec![bonus],
    };
    s.mechanics
        .auto_blast_attacks
        .insert(UnitId(0), [("skill".into(), rule)].into());
    s
}

fn add_dot(s: &mut Scenario, owner: UnitId, target: Target) {
    for unit in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            unit.id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.)].into(),
                resistance: [(Element::Fire, 0.)].into(),
            },
        );
    }
    let mut dot = war_buff(s, "dot", &[]);
    let def = s.mechanics.modifier_definitions.get_mut("dot").unwrap();
    def.properties.push(PropertyChange {
        property: Property::Dot(Element::Fire),
        value: Expression::Constant { value: 1. },
    });
    def.lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 2,
    });
    if let Effect::AddModifier {
        target: recipient, ..
    } = &mut dot
    {
        *recipient = target;
    }
    s.mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, vec![dot]));
}

#[test]
fn single_attack_dot_bonus() {
    for marked in [false, true] {
        for (bonus, hp) in [(0., 990.), (-1., 990.), (1., 920.)] {
            let mut s = paired_turn(bonus);
            if marked {
                add_dot(&mut s, UnitId(0), Target::AllEnemies);
            }
            for skill_first in [false, true] {
                if skill_first {
                    s.allies[0].actions.reverse();
                }
                let mut battle = BattleSession::new(&s, 42).unwrap();
                let (id, ops) = normal_turn(&mut battle);
                assert_eq!(ops.len(), 2);
                for (index, op) in ops.iter().enumerate() {
                    assert_eq!(op.action, index);
                    assert_eq!(battle.legal_primary_targets(id, op).unwrap(), [UnitId(1)]);
                }
                let result = simulate(&s, 42).unwrap();
                assert_eq!(
                    state(&result, UnitId(1)).hp,
                    hp,
                    "dot={marked}, bonus={bonus}, skill_first={skill_first}"
                );
            }
        }
    }
}

#[test]
fn only_the_scored_action_receives_its_dot_and_lowest_hp_bonuses() {
    // 满血普攻为 1.25 + 50 + 1 分。战技只按生命评分。
    for (bonus, hp) in [(50., 990.), (51., 990.), (52., 920.)] {
        let mut s = paired_turn(bonus);
        add_dot(&mut s, UnitId(0), Target::AllEnemies);
        let scores = s.mechanics.break_blast_targets.get_mut(&UnitId(0)).unwrap();
        scores.get_mut("basic").unwrap().prefer_lowest_hp = true;
        scores.insert("skill".into(), health_score([100, 0, 0]));
        let result = simulate(&s, 42).unwrap();
        close(state(&result, UnitId(1)).hp, hp);
    }
}

#[test]
fn healing_and_marked_skills_compare_the_same_dot_bonus_in_the_other_formation() {
    // 副阵列普攻为 125 + 50 分。群攻覆盖的主阵列没有标记。
    for (score, hp) in [(175., 190.), (176., 200.)] {
        for mut s in [
            marked_turn(ActionKind::Basic, score, UnitId(3)),
            healing_turn([score; 2]),
        ] {
            add_dot(&mut s, UnitId(3), Target::SelfUnit);
            let scores = s.mechanics.break_blast_targets.get_mut(&UnitId(1)).unwrap();
            scores.get_mut("normal").unwrap().single = SingleAttackScoring::HealthWithDotBonus;
            let result = simulate(&s, 1).unwrap();
            close(state(&result, UnitId(3)).hp, hp);
        }
    }
}

#[test]
fn taunted_basic_scores_the_center_and_its_visible_neighbors() {
    for (hidden, main, center) in [(false, 1000., 990.), (true, 920., 1000.)] {
        let mut s = blast_turn(ActionKind::Basic, 0, [0; 3], 0.);
        add_detached_taunt(&mut s);
        append_detached_enemy(&mut s, UnitId(5));
        if hidden {
            let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
            s.mechanics.register_trigger(Trigger::new(
                UnitId(5),
                BattleEvent::BattleStart,
                vec![hide],
            ));
        }
        let scores = s.mechanics.break_blast_targets.get_mut(&UnitId(1)).unwrap();
        scores.insert("normal".into(), health_score([0, 0, 100]));
        let result = simulate(&s, 1).unwrap();
        close(state(&result, UnitId(2)).hp, main);
        close(state(&result, UnitId(4)).hp, center);
    }
}

#[test]
fn comparison_preserves_target_draws_in_both_action_orders() {
    for (bonus, winner) in [(0., 0), (1., 1)] {
        let mut s = paired_turn(bonus);
        s.waves[0].push(unit(UnitId(2), 1.));
        add_dot(&mut s, UnitId(0), Target::AllEnemies);
        for attack in &mut s.allies[0].actions {
            for amount in [1., 2., 4., 8.] {
                attack
                    .effects
                    .push(damage(amount, Target::EnemyRandomUniform));
            }
        }
        let mut control = s.clone();
        control.mechanics.auto_blast_attacks.clear();
        control.allies[0].actions.swap(0, winner);
        let hp = |scene: &Scenario, seed| {
            let result = simulate(scene, seed).unwrap();
            [UnitId(1), UnitId(2)].map(|id| state(&result, id).hp)
        };
        // 不同伤害值按二进制记录四次落点，逐种子与直接执行胜出动作的结果比较。
        let seeds = [0, 1, 42, u64::MAX];
        let expected = seeds.map(|seed| hp(&control, seed));
        assert!(expected.iter().any(|&pair| pair != expected[0]));
        for _ in 0..2 {
            assert_eq!(seeds.map(|seed| hp(&s, seed)), expected);
            s.allies[0].actions.reverse();
        }
    }
}

#[test]
fn comparison_follows_the_preferred_target_in_the_redirected_formation() {
    // 3 号两成生命得 125 分，4 号满血得 1.25 分。主阵列的对照动作固定 100 分。
    for (redirect, preferred, basic, skill, main, taunted) in [
        (ActionKind::Basic, "normal", 100, [0; 3], 920., 190.),
        (ActionKind::Skill, "skill", 0, [100, 0, 0], 990., 120.),
    ] {
        let mut s = blast_turn(redirect, basic, skill, 0.);
        append_detached_enemy(&mut s, UnitId(4));
        let mark = war_buff(&mut s, "focus", &[]);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(4),
            BattleEvent::BattleStart,
            vec![mark],
        ));
        s.mechanics
            .enemy_target_modifiers
            .insert(UnitId(1), [(preferred.into(), "focus".into())].into());
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, main);
        close(state(&r, UnitId(3)).hp, 200.);
        close(state(&r, UnitId(4)).hp, 1000.);

        taunt_party(&mut s, UnitId(3));
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, 1000.);
        close(state(&r, UnitId(3)).hp, taunted);
    }
}

#[test]
fn a_skipped_basic_leaves_the_skill_available_for_automatic_play() {
    let mut s = paired_turn(-1.);
    add_dot(&mut s, UnitId(0), Target::AllEnemies);
    let skip = war_buff(&mut s, "skip", &[]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![skip],
    ));
    s.mechanics
        .auto_skip_with_modifier
        .insert(UnitId(0), [("basic".into(), "skip".into())].into());
    for _ in 0..2 {
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 920.);
        let mut battle = BattleSession::new(&s, 42).unwrap();
        let (id, ops) = normal_turn(&mut battle);
        assert_eq!(ops.len(), 2);
        let basic = ops
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == ActionKind::Basic)
            .unwrap();
        battle
            .submit_targeted(id, basic.clone(), UnitId(1))
            .unwrap();
        let BattleStep::Finished(result) = battle.advance().unwrap() else {
            panic!("missing basic result")
        };
        close(state(result, UnitId(1)).hp, 990.);
        s.allies[0].actions.reverse();
    }
}

#[test]
fn preferred_center_keeps_the_lowest_hp_bonus_on_the_lowest_legal_enemy() {
    // 副阵列中 3 号生命最低，普攻按强度优先选满血的 4 号，得 100 分。
    for (bonus, main, side) in [(0., 1000., 990.), (0.5, 920., 1000.)] {
        let mut s = blast_turn(ActionKind::Basic, 0, [0; 3], bonus);
        append_detached_enemy(&mut s, UnitId(4));
        s.mechanics.elite_enemies.insert(UnitId(4));
        war_buff(&mut s, "focus", &[]);
        let preference = EnemyScore {
            prefer_lowest_hp: false,
            strength: [0., 10., 20.],
            neighbors: [0.; 3],
            modifier: "focus".into(),
            ranges: vec![],
        };
        s.mechanics
            .enemy_scores
            .insert(UnitId(1), [("normal".into(), preference)].into());
        let scores = s.mechanics.break_blast_targets.get_mut(&UnitId(1)).unwrap();
        scores.get_mut("normal").unwrap().prefer_lowest_hp = true;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, main);
        close(state(&r, UnitId(3)).hp, 200.);
        close(state(&r, UnitId(4)).hp, side);
    }
}

#[test]
fn a_pair_keeps_the_position_of_an_earlier_independent_action() {
    for kind in [ActionKind::Basic, ActionKind::Skill] {
        let mut s = paired_turn(1.);
        let independent = Action {
            kind,
            ..action("independent", vec![damage(30., Target::AbilityTarget)])
        };
        s.allies[0].actions.insert(0, independent);
        for _ in 0..2 {
            let r = simulate(&s, 42).unwrap();
            close(state(&r, UnitId(1)).hp, 970.);
            s.allies[0].actions.swap(1, 2);
        }
    }
}
