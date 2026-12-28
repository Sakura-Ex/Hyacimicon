//! 入场传递第一份控制时，保护消耗回调可以改变尚未传递的原件或收回忆灵。
use super::*;
use battle_core::expression::Expression;

const OWNER: UnitId = UnitId(0);
const ENEMY: UnitId = UnitId(1);
const SPRITE: UnitId = UnitId(2);
const CONTROL: &str = "cw/status/control";
const GUARD: &str = "cw/status/guard";

fn share(s: &mut Scenario, id: &str) {
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SPRITE,
            modifier: id.into(),
            direction: StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Shared,
        });
}

fn own_control(stacks: f64) -> Effect {
    Effect::AddModifier {
        id: CONTROL.into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: stacks },
    }
}

fn on_guard_removed(effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    s.max_av = 1.;
    s.mechanics.memosprites.push(Memosprite {
        owner: OWNER,
        unit: unit(SPRITE, 10.),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let control = timed_status(
        &mut s,
        "control",
        StatusKind::Control,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .max_stacks = 2;
    let guard = timed_status(
        &mut s,
        "guard",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.control_resists.insert(GUARD.into());
    share(&mut s, GUARD);
    share(&mut s, CONTROL);
    // 主人先后持有敌方和自己的控制。忆灵先接收保护，再抵抗敌方的那一份。
    s.mechanics
        .register_trigger(Trigger::new(ENEMY, BattleEvent::BattleStart, vec![control]));
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![
            own_control(1.),
            guard,
            Effect::SummonMemosprite { id: SPRITE },
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::RemovedModifier { id: GUARD.into() },
                then_effects: effects,
                else_effects: vec![],
            }],
        )
    });
    s
}

#[test]
fn entry_skips_removed_original_and_keeps_its_replacement() {
    for reapply in [true, false] {
        let mut effects = vec![Effect::RemoveModifier {
            id: CONTROL.into(),
            target: Target::SelfUnit,
            from_any_source: false,
        }];
        if reapply {
            effects.push(own_control(2.));
        }
        let s = on_guard_removed(effects);
        let r = simulate(&s, 1).unwrap();
        let received = &state(&r, SPRITE).modifiers;
        assert_eq!(received.len(), usize::from(reapply));
        if reapply {
            assert_eq!(received[0].id, CONTROL);
            assert_eq!(received[0].source, EventId::Unit(OWNER));
            assert_eq!(received[0].stacks, 2);
        }
    }
}

#[test]
fn entry_reads_stack_changes_on_a_surviving_original() {
    let s = on_guard_removed(vec![Effect::AddModifierStacks {
        id: CONTROL.into(),
        amount: 1,
        target: Target::SelfUnit,
        from_any_source: false,
    }]);
    let r = simulate(&s, 1).unwrap();
    let received = &state(&r, SPRITE).modifiers;
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].source, EventId::Unit(OWNER));
    assert_eq!(received[0].stacks, 2);
}

fn recall_during_entry(resummon: bool) -> Scenario {
    use battle_core::modifiers::CurrencyWarsProperty::FrontStrengthBonus;

    let mut s = on_guard_removed(vec![Effect::DismissMemosprite { id: SPRITE }]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.memosprites[0].currency_wars = Some(CurrencyWarsPanel {
        reductions: vec![0.25],
        ..Default::default()
    });
    // 这条链接排在控制之后，只有完成入场的实例才能获得它。
    let bonus = timed_status(
        &mut s,
        "bonus",
        StatusKind::Buff,
        2,
        &[Property::MaxHpFlat],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    share(&mut s, "cw/status/bonus");
    s.mechanics.register_trigger_at(
        -1,
        Trigger::new(OWNER, BattleEvent::BattleStart, vec![bonus]),
    );
    // 退场时主人才获得强度增幅，只有重召实例的入场快照包含它。
    s.mechanics.memosprite_inheritance.insert(
        SPRITE,
        vec![MemospriteInheritance {
            stat: InheritedStat::CurrencyWars(InheritedCurrencyWarsStat::FrontStrengthBonus),
            mode: InheritanceMode::Snapshot,
            ratio: 1.,
        }],
    );
    let gain = war_buff(&mut s, "gain", &[(FrontStrengthBonus, 0.5)]);
    let mut exit = vec![count(10.), gain];
    if resummon {
        exit.push(Effect::SummonMemosprite { id: SPRITE });
    }
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleEvent::MemospriteExit, exit));
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::MemospriteEnter,
        vec![
            count(1.),
            Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "cw/status/bonus".into(),
                    target: Target::EventTarget,
                },
                then_effects: vec![Effect::Energy {
                    amount: 2.,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            },
        ],
    ));
    s
}

#[test]
fn recall_stops_binding_but_preserves_the_retired_panel() {
    for resummon in [false, true] {
        let r = simulate(&recall_during_entry(resummon), 1).unwrap();
        let old = state(&r, SPRITE);
        assert!(!old.alive);
        assert_eq!(old.unconverted_strength, Some(100.));
        assert!(old.modifiers.is_empty(), "{:?}", old.modifiers);
        close(old.max_hp, 1000.);
        close(old.damage_reduction, 0.25);
        close(old.energy, 0.);
        close(state(&r, OWNER).energy, if resummon { 11. } else { 10. });
        if resummon {
            let new = state(&r, UnitId(3));
            assert!(new.alive);
            assert_eq!(new.unconverted_strength, Some(150.));
            close(new.damage_reduction, 0.25);
            close(new.energy, 2.);
            close(new.max_hp, 1001.);
            assert_eq!(new.modifiers.len(), 3);
        }
    }
}

#[test]
fn recall_keeps_hp_from_a_copy_received_before_the_interruption() {
    let mut s = recall_during_entry(false);
    // 把生命增益作为第一条复制链接，退场时已接收的副本仍在。
    let links = &mut s.mechanics.memosprite_status_links;
    links.rotate_right(1);
    links[0].mode = StatusLinkMode::Copy;
    let r = simulate(&s, 1).unwrap();
    let old = state(&r, SPRITE);
    assert!(!old.alive);
    assert_eq!(old.modifiers.len(), 1);
    assert_eq!(old.modifiers[0].id, "cw/status/bonus");
    close(old.max_hp, 1001.);
    close(old.hp, 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn nested_resummon_reports_exit_then_only_the_new_entry() {
    let r = battle_core::diagnostics::simulate(&recall_during_entry(true), 1, true).unwrap();
    let boundaries: Vec<_> = r
        .events
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "memosprite_enter" | "memosprite_exit"))
        .map(|e| (e.kind.as_str(), e.actor.clone()))
        .collect();
    assert_eq!(
        boundaries,
        [
            ("memosprite_exit", EventId::Unit(SPRITE)),
            ("memosprite_enter", EventId::Unit(UnitId(3))),
        ]
    );
}
