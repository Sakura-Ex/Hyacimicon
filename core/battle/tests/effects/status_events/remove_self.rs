//! 合成状态响应。施加者和受击者各持一份同名状态，用回能记录回调次数。
use super::*;
use battle_core::expression::Expression;

const SOURCE: UnitId = UnitId(0);
const HOLDER: UnitId = UnitId(1);

fn apply() -> Effect {
    Effect::AddModifier {
        id: "mark".into(),
        target: Target::AllEnemies,
        stacks: Expression::Constant { value: 1. },
    }
}

fn strike(mode: StackMode, effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    let own = war_buff(&mut s, "mark", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("mark")
        .unwrap()
        .stack_mode = mode;
    s.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::BattleStart,
        vec![own, apply()],
    ));
    s.mechanics.modifier_target_triggers.insert(
        "mark".into(),
        vec![ModifierTrigger {
            event: BattleEvent::Hit,
            effects,
        }],
    );
    s.allies[0].actions = vec![action(
        "strike",
        vec![Effect::RemoveSelfModifier, damage(1., Target::AllEnemies)],
    )];
    s
}

#[test]
fn independent_callbacks_each_consume_one_and_leave_reapplications_alone() {
    let mut s = strike(
        StackMode::Independent,
        vec![
            Effect::RemoveSelfModifier,
            Effect::RemoveSelfModifier,
            count(1.),
        ],
    );
    s.mechanics.triggers[0].effects.push(apply());
    s.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::ModifierRemoved,
        vec![count(10.), apply(), Effect::RemoveSelfModifier],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, SOURCE).energy, 22.);
    assert_eq!(state(&r, SOURCE).modifiers.len(), 1);
    assert_eq!(state(&r, HOLDER).modifiers.len(), 2);
}

#[test]
fn refresh_keeps_the_binding_and_replacement_invalidates_it() {
    for (mode, remaining) in [(StackMode::AddBySource, 0), (StackMode::ReplaceGlobal, 1)] {
        let s = strike(mode, vec![apply(), Effect::RemoveSelfModifier, count(1.)]);
        let r = simulate(&s, 1).unwrap();
        close(state(&r, SOURCE).energy, 1.);
        assert_eq!(state(&r, HOLDER).modifiers.len(), remaining);
    }
}

#[test]
fn nested_responses_restore_the_outer_holder() {
    let mut s = strike(
        StackMode::AddBySource,
        vec![count(1.), Effect::RemoveSelfModifier],
    );
    s.mechanics.modifier_triggers.insert(
        "mark".into(),
        vec![ModifierTrigger {
            event: BattleEvent::EnergyGained,
            effects: vec![Effect::RemoveSelfModifier],
        }],
    );
    let r = simulate(&s, 1).unwrap();
    assert!(state(&r, SOURCE).modifiers.is_empty());
    assert!(state(&r, HOLDER).modifiers.is_empty());
}

#[test]
fn hit_end_uses_the_original_installation() {
    for root in [false, true] {
        for replace in [false, true] {
            let mut s = strike(
                StackMode::ReplaceGlobal,
                vec![Effect::AtHitEnd {
                    root,
                    effects: vec![Effect::RemoveSelfModifier, count(1.)],
                }],
            );
            if replace {
                s.mechanics
                    .register_trigger(Trigger::new(SOURCE, BattleEvent::Hit, vec![apply()]));
            }
            let r = simulate(&s, 1).unwrap();
            close(state(&r, SOURCE).energy, 1.);
            assert_eq!(state(&r, SOURCE).modifiers.len(), 1);
            assert_eq!(state(&r, HOLDER).modifiers.len(), usize::from(replace));
        }
    }
}

#[test]
fn linked_hit_removes_the_listener_and_synchronizes_shared_copies() {
    let sprite = UnitId(2);
    let mut s = strike(StackMode::AddBySource, vec![Effect::RemoveSelfModifier]);
    s.mechanics.memosprites.push(Memosprite {
        owner: SOURCE,
        unit: unit(sprite, 1.),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: sprite,
            modifier: "mark".into(),
            direction: StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Shared,
        });
    s.mechanics.triggers[0]
        .effects
        .insert(0, Effect::SummonMemosprite { id: sprite });
    // 忆灵出手，敌方状态先移除。主人监听移除事件，消耗自己的原件并同步忆灵镜像。
    s.mechanics.modifier_triggers.insert(
        "mark".into(),
        vec![ModifierTrigger {
            event: BattleEvent::EnergyGained,
            effects: vec![Effect::RemoveSelfModifier],
        }],
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(HOLDER.into()),
        ..Trigger::new(SOURCE, BattleEvent::ModifierRemoved, vec![count(3.)])
    });
    s.allies[0].actions = vec![action(
        "pair",
        vec![Effect::LinkedAttackInstance {
            memosprite: sprite,
            effects: vec![damage(1., Target::AllEnemies)],
        }],
    )];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, SOURCE).energy, 3.);
    for id in [SOURCE, HOLDER, sprite] {
        assert!(state(&r, id).modifiers.is_empty());
    }
}

#[test]
fn removal_listener_consumes_its_own_installation() {
    let mut s = strike(StackMode::AddBySource, vec![Effect::RemoveSelfModifier]);
    war_buff(&mut s, "observer", &[]);
    s.mechanics.triggers[0].effects.push(Effect::AddModifier {
        id: "observer".into(),
        target: Target::AllEnemies,
        stacks: Expression::Constant { value: 1. },
    });
    s.mechanics.modifier_triggers.insert(
        "observer".into(),
        vec![ModifierTrigger {
            event: BattleEvent::ModifierRemoved,
            effects: vec![Effect::RemoveSelfModifier, count(1.)],
        }],
    );
    let r = simulate(&s, 1).unwrap();
    close(state(&r, SOURCE).energy, 1.);
    assert!(state(&r, HOLDER).modifiers.is_empty());
    assert_eq!(state(&r, SOURCE).modifiers.len(), 1);
}
