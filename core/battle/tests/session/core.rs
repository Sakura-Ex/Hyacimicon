//! 默认构建的简短主流程检查，保持正式入口独立于诊断功能。
use crate::common;
use battle_core::{
    batch::{run_batch, BatchRequest},
    engine::{simulate, simulate_cancellable, BattleSession, BattleStep},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};
use common::*;

/// 提供局面层已经选好阵容与技能的最小战斗配置。
fn prepared() -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("strike", vec![damage(1000.0, Target::AllEnemies)])];
    scenario(vec![hero], vec![vec![unit(UnitId(1), 10.0)]])
}

#[test]
fn prepared_input_executes_through_the_production_api() {
    let input = prepared();
    let result = simulate(&input, 7).unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
    close(result.elapsed_av, 100.0);
    close(input.allies[0].initial_hp, 1000.0);
}

#[test]
fn sessions_keep_the_same_public_api_with_or_without_diagnostics() {
    let input = prepared();
    let mut session = BattleSession::new(&input, 7).unwrap();
    loop {
        let (id, choice) = match session.advance().unwrap() {
            BattleStep::Decision(d) => (d.id, d.legal.first().cloned()),
            BattleStep::Finished(r) => {
                assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
                break;
            }
        };
        session.submit(id, choice).unwrap();
        assert!(session.submit(id, None).is_err());
    }
}

#[test]
fn cancellation_and_batch_frequencies_keep_their_runtime_meaning() {
    let input = prepared();
    let cancelled = simulate_cancellable(&input, 7, &mut || true).unwrap();
    assert_eq!(
        (cancelled.outcome, cancelled.termination),
        (Outcome::Incomplete, Termination::Cancelled)
    );
    let batch = run_batch(&input, &BatchRequest { trials: 3, seed: 7 }, &mut || false).unwrap();
    assert_eq!(
        (batch.completed, batch.wins, batch.win_rate),
        (3, 3, Some(1.0))
    );
}

#[test]
fn timed_trigger_requires_positive_duration_and_unlimited_trigger_still_runs() {
    let mut input = scenario(
        vec![unit(UnitId(0), 1.0)],
        vec![vec![unit(UnitId(1), 200.0)]],
    );
    input.max_av = 125.0;
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::TurnEnd,
        subject: Some(UnitId(1).into()),
        action: None,
        uses: 0,
        effects: vec![Effect::Energy {
            amount: 7.0,
            target: Target::SelfUnit,
        }],
        expires_on: Some(BattleEvent::NormalTurnStartEnd),
        duration: 0,
    });
    assert_eq!(
        BattleSession::new(&input, 7).err().as_deref(),
        Some("mechanics.triggers[0].duration must be positive when expires_on is set (owner Unit(UnitId(1)))"),
    );

    let mut grouped = input.clone();
    let invalid = grouped.mechanics.triggers.pop().unwrap();
    grouped.mechanics.register_trigger_at(-70, invalid);
    let problem = BattleSession::new(&grouped, 7).err().unwrap();
    assert!(
        problem.contains("priority_triggers[-70][0].duration"),
        "{problem}"
    );
    input.mechanics.triggers[0].duration = 2;
    let timed = simulate(&input, 7).unwrap();
    close(state(&timed, UnitId(1)).energy, 7.0);

    input.mechanics.triggers[0].expires_on = None;
    input.mechanics.triggers[0].duration = 0;
    let unlimited = simulate(&input, 7).unwrap();
    close(state(&unlimited, UnitId(1)).energy, 14.0);
}

#[test]
fn invalid_insert_declarations_fail_before_the_first_turn() {
    let mut s = prepared();
    let mut effect = Action::insert_effects("save", idle().effects);
    effect.sp_gain = 1;
    s.allies[0].actions.push(effect);
    let problem = |s: &Scenario| {
        BattleSession::new(s, 7)
            .err()
            .expect("应在建场时拒绝无效的插入声明")
    };
    assert!(problem(&s).contains("invalid or duplicate inserted effect UnitId(0)/\"save\""));
    s.allies[0].actions[1].sp_gain = 0;
    assert!(BattleSession::new(&s, 7).is_ok());
    s.mechanics.set_insert_action_priority(
        UnitId(0),
        RequestKind::InsertEffects,
        "save",
        InsertActionPriority::Chain,
    );
    assert!(problem(&s).contains("insert_action_priorities[UnitId(0)][0]"));
    s.mechanics.insert_action_priorities.clear();
    s.mechanics
        .set_insert_ability_priority(UnitId(0), "missing", InsertAbilityPriority::HealSelf);
    assert!(problem(&s).contains("insert_abilities[UnitId(0)][\"missing\"]"));
}

#[test]
fn ordinary_timed_modifier_requires_positive_ticks() {
    let mut input = scenario(
        vec![unit(UnitId(0), 1.0)],
        vec![vec![unit(UnitId(1), 200.0)]],
    );
    input.max_actions = 1;
    input.mechanics.modifier_definitions.insert(
        "opening_buff".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 0,
            }),
            properties: vec![],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::AddModifier {
            id: "opening_buff".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1.0 },
        }],
        expires_on: None,
        duration: 0,
    });
    assert_eq!(
        BattleSession::new(&input, 7).err().as_deref(),
        Some("mechanics.modifier_definitions[\"opening_buff\"].lifetime.ticks must be positive"),
    );

    input
        .mechanics
        .modifier_definitions
        .get_mut("opening_buff")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .ticks = 2;
    let result = simulate(&input, 7).unwrap();
    let modifiers = &state(&result, UnitId(1)).modifiers;
    assert_eq!(modifiers.len(), 1);
    assert_eq!(modifiers[0].id, "opening_buff");
    assert_eq!(modifiers[0].remaining_ticks, Some(1));
}
