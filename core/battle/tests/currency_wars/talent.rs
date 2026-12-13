//! 机制文本的编译错误、绑定隔离和复用。
use crate::common::*;
use battle_core::{engine::simulate, model::*};

const RULES: &str = include_str!("../../rules/blade-front.talent");

#[test]
fn rejects_invalid_instructions_references_and_contexts_at_compile_time() {
    for (body, expected) in [
        ("on hp_lost\nrequest missing\nend", "unknown follow-up"),
        ("on hp_lost\nadd missing 1\nend", "unknown variable"),
        ("on turn_start\nrestore 1\nend", "invalid instruction"),
        ("on hp_lost\nrestore NaN\nend", "invalid number"),
        ("on hp_lost\nrestore 2\nend", "fraction"),
        ("on hp_lost\nrestore $bad\nend", "unknown parameter"),
        ("on hp_lost\nrestore 1", "missing end"),
        ("on hp_lost\nstack missing\nend", "invalid instruction"),
        ("var a 1\nvar a 2", "duplicate variable"),
        ("support_cost 0.5 0.2 0 0 0.1", "invalid support cost"),
        ("on bogus", "unknown event"),
        (
            "replace wound recoverable_hp_reduction @missing",
            "unknown variable",
        ),
        ("replace wound max_hp_flat -@missing", "unknown variable"),
        (
            "var n 0\non hp_lost\naccumulate_hp_loss n 0.2 1\nend",
            "loss cap",
        ),
        (
            "var n 0\non turn_start\naccumulate_hp_loss n 0.2 0.6\nend",
            "invalid instruction",
        ),
    ] {
        let source = format!("talent 1 test front 4.7\n{body}");
        let error = TalentTemplate::compile(&source, 1).unwrap_err();
        assert!(
            error.contains("line ") && error.contains(expected),
            "{error}"
        );
    }
    let nested = format!(
        "talent 1 test front 4.7\non hp_lost\n{}",
        "if hp_below 0.1\n".repeat(50)
    );
    assert!(TalentTemplate::compile(&nested, 1)
        .unwrap_err()
        .contains("nesting"));
    for stars in [0, 4] {
        assert!(TalentTemplate::compile(RULES, stars).is_err());
    }
}

#[test]
fn one_template_binds_two_owners_and_resets_each_simulation() {
    let template = TalentTemplate::compile(RULES, 3).unwrap();
    assert_eq!(template.game_version(), "4.7");
    let mut s = scenario(
        vec![unit("first", 100.0), unit("second", 90.0)],
        vec![vec![unit("enemy", 1.0)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1.0 },
            minimum_hp: 0.0,
            target: Target::AllAllies,
        }],
    )];
    template.install(&mut s, "first").unwrap();
    template.install(&mut s, "second").unwrap();
    for _ in 0..2 {
        let r = simulate(&s, 42).unwrap();
        for owner in ["first", "second"] {
            let u = state(&r, owner);
            close(u.hp, 1000.0);
            assert_eq!(u.modifiers[0].id, format!("cw/blade/{owner}/damage"));
            assert_eq!(u.modifiers[0].source, owner);
            close(u.dynamic_values["blade.extra_remaining"], 1.0);
        }
    }
}

#[test]
fn rejects_conflicts_before_mutating_the_scene() {
    let template = TalentTemplate::compile(RULES, 2).unwrap();
    let mut s = scenario(vec![unit("a", 100.0)], vec![vec![unit("enemy", 1.0)]]);
    assert!(template.install(&mut s, "unknown").is_err());
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        row: BattleRow::Back,
        ..Default::default()
    });
    assert!(template.install(&mut s, "a").is_err());
    s.mechanics.currency_wars.clear();
    s.allies[0].actions.push(action("blade.charged", vec![]));
    assert!(template.install(&mut s, "a").is_err());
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
    TalentTemplate::compile(include_str!("../../rules/permanent-wound.talent"), 1)
        .unwrap()
        .install(&mut conflict, "b")
        .unwrap();
    assert!(conflict.add_permanent_wound().is_err());
    assert_eq!(conflict.mechanics.triggers.len(), 1);
    assert!(!conflict.mechanics.dynamic_values.contains_key("a"));
    s.add_permanent_wound().unwrap();
    assert!(s.add_permanent_wound().is_err());
    for _ in 0..2 {
        let result = simulate(&s, 42).unwrap();
        close(state(&result, "a").max_hp, 1000.0);
        close(state(&result, "a").recoverable_hp_cap, 900.0);
        close(state(&result, "b").max_hp, 1000.0);
        close(
            state(&result, "b").dynamic_values["permanent_wound.reduction"],
            0.0,
        );
        assert!(!state(&result, "enemy")
            .dynamic_values
            .contains_key("permanent_wound.reduction"));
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
fn invalid_status_files_leave_scene_unchanged() {
    let mut s = scenario(vec![unit("a", 90.0)], vec![vec![unit("caster", 100.0)]]);
    for body in ["NaN", "-0.1", "1.2", "0.3\nextra"] {
        let source = format!("status 1 drain 4.7\nreplace_global recoverable_hp_reduction {body}");
        assert!(s.register_status(&source, Target::SelfUnit).is_err());
    }
    assert!(s.mechanics.modifier_definitions.is_empty());
}

#[test]
fn independent_text_controls_star_values_without_a_character_adapter() {
    let source = "talent 1 probe front synthetic
        rank start 3 5 7
        var count 0
        on turn_start
            set count $start
            add count 1
        end";
    for (stars, expected) in [(1, 4.0), (2, 6.0), (3, 8.0)] {
        let mut s = scenario(vec![unit("hero", 100.0)], vec![vec![unit("enemy", 1.0)]]);
        s.max_actions = 1;
        TalentTemplate::compile(source, stars)
            .unwrap()
            .install(&mut s, "hero")
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "hero").dynamic_values["probe.count"], expected);
    }
}
