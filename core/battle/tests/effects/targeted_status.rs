use crate::common::{action, close, damage, scenario, state, unit, war_buff};
use battle_core::{
    elements::Element,
    engine::{simulate, BattleSession},
    expression::Expression,
    model::*,
    modifiers::Property,
};

const OWNER: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);

fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(OWNER, 100.)],
        vec![vec![unit(FIRST, 1.), unit(SECOND, 1.)]],
    );
    s.max_actions = 1;
    s
}
#[test]
fn only_the_marked_enemy_takes_the_source_bonus() {
    let mut s = scene();
    s.waves[0][1].initial_hp = 800.;
    war_buff(&mut s, "mark", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("mark")
        .unwrap()
        .properties
        .push(battle_core::modifiers::PropertyChange {
            property: Property::VulnerabilityFromSource,
            value: Expression::Constant { value: 0.25 },
        });
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "mark".into(),
            target: Target::EnemyLowestHp,
            stacks: Expression::Constant { value: 1. },
        }],
    ));
    s.allies[0].actions = vec![action("shot", vec![damage(100., Target::AbilityTarget)])];
    s.mechanics
        .required_enemy_marks
        .insert(OWNER, [("shot".into(), "mark".into())].into());
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FIRST).hp, 1000.);
    close(state(&r, SECOND).hp, 675.);
}
fn implant(names: &[&str]) -> Effect {
    Effect::ImplantRandomWeakness {
        target: Target::AbilityTarget,
        modifiers: names.iter().map(|s| String::from(*s)).collect(),
        missing_weight: 1,
        attached_weight: 0,
    }
}
fn candidates() -> Scenario {
    let mut s = scene();
    s.waves[0].truncate(1);
    s.mechanics
        .natural_weaknesses
        .insert(FIRST, vec![Element::Wind]);
    for (name, element) in [
        ("air", Element::Wind),
        ("ice", Element::Ice),
        ("fire", Element::Fire),
    ] {
        war_buff(&mut s, name, &[]);
        s.mechanics
            .modifier_weaknesses
            .insert(name.into(), vec![element]);
    }
    s
}
#[test]
fn separate_candidate_lists_can_share_their_first_name() {
    let mut s = candidates();
    s.allies[0].actions = vec![action(
        "attach",
        vec![
            damage(1., Target::AbilityTarget),
            implant(&["air", "ice"]),
            implant(&["air", "fire"]),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let w = state(&r, FIRST).weaknesses.as_ref().unwrap();
    assert_eq!(w.attached, [Element::Ice, Element::Fire].into());
    assert_eq!(w.all.len(), 3);
}
#[test]
fn duplicate_implant_elements_fail_at_setup() {
    let mut s = candidates();
    s.allies[0].actions = vec![action("attach", vec![implant(&["ice", "ice"])])];
    assert!(BattleSession::new(&s, 1).is_err());
}

#[test]
fn weakness_source_distinguishes_natural_implanted_and_missing_per_target() {
    use battle_core::weakness::{WeaknessElement, WeaknessSource};

    let target = Target::ContextTarget;
    let has = |source| Condition::HasWeakness {
        target,
        element: WeaknessElement::Fixed(Element::Wind),
        source,
    };
    let grant = |amount| Effect::Energy { amount, target };
    // 先检查有效弱点，再反查天然弱点。即使同属性植入重叠，天然弱点仍然成立。
    let classify = Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![Effect::Conditional {
            condition: has(WeaknessSource::Effective),
            then_effects: vec![Effect::Conditional {
                condition: Condition::Not {
                    condition: Box::new(has(WeaknessSource::Natural)),
                },
                then_effects: vec![grant(10.)],
                else_effects: vec![grant(1.)],
            }],
            else_effects: vec![grant(20.)],
        }],
    };
    let mut s = scene();
    s.mechanics.natural_weaknesses = [(FIRST, vec![Element::Wind]), (SECOND, vec![])].into();
    war_buff(&mut s, "gust", &[]);
    s.mechanics
        .modifier_weaknesses
        .insert("gust".into(), vec![Element::Wind]);
    s.allies[0].actions = vec![action(
        "probe",
        vec![
            Effect::AddModifier {
                id: "gust".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies,
            },
            classify.clone(),
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, FIRST).energy, 1.);
    close(state(&result, SECOND).energy, 10.);

    s.allies[0].actions[0].effects.extend([
        Effect::RemoveModifier {
            id: "gust".into(),
            from_any_source: false,
            target: Target::AllEnemies,
        },
        classify,
    ]);
    let result = simulate(&s, 7).unwrap();
    close(state(&result, FIRST).energy, 2.);
    close(state(&result, SECOND).energy, 30.);
}
