//! 用真实回调复查生命、状态和周期效果的身份与版本。
use super::*;
use crate::expression::Expression;
use crate::modifiers::{Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit};

const HERO: UnitId = UnitId(0);
const OWNER: UnitId = UnitId(1);
const PART: UnitId = UnitId(2);

fn scene() -> Scenario {
    let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
        "../../../../examples/duel.json"
    ))
    .unwrap()
    .battle;
    let mut part = scene.waves[0][0].clone();
    part.id = PART;
    scene.waves[0].push(part);
    scene
}

#[test]
fn unit_life_tracks_the_binding_and_each_revival_separately() -> Result<(), String> {
    let mut scene = scene();
    for enemy in &mut scene.waves[0] {
        enemy.revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
    }
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    let member = state.life_ref(PART);
    let owner = state.life_ref(OWNER);
    let unbound = state.unit_life(PART);
    // 两个单位的阶段和剩余次数完全相同，首次绑定已改变扣血对象。
    state.share_hp(OWNER, &[PART])?;
    assert!(member.is_current(&state));
    assert!(owner.is_current(&state));
    assert!(!unbound.same_life(&state));
    assert!(!unbound.living(&state));
    let first = state.unit_life(PART);
    state.share_hp(OWNER, &[PART])?;
    assert!(first.can_receive_hit(&state));

    state.apply_effect(PART, "defeat".into(), &Effect::ForceDefeatSelf)?;
    assert_eq!(state.units[PART].revivals_left, 0);
    assert!(!member.is_current(&state));
    assert!(owner.is_current(&state));
    assert!(!first.same_life(&state));

    let member = state.life_ref(PART);
    let second = state.unit_life(PART);
    assert!(second.can_receive_hit(&state));
    state.resolve_independent_damage(
        state.unit_participants(HERO),
        PART,
        "hit".into(),
        combat::IndependentDamage::Plain,
        200.,
    )?;
    assert_eq!(state.units[OWNER].revivals_left, 0);
    assert!(member.is_current(&state));
    assert!(!owner.is_current(&state));
    assert!(!second.same_life(&state));
    assert!(!second.living(&state));
    assert!(state.unit_life(PART).living(&state));
    assert!(state.unit_life(PART).can_receive_hit(&state));
    Ok(())
}

#[test]
fn pending_phase_blocks_hits_before_it_changes_the_pool_version() -> Result<(), String> {
    let mut scene = scene();
    scene.mechanics.enemy_phases.insert(
        OWNER,
        vec![EnemyPhase {
            max_hp: 300.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    state.share_hp(OWNER, &[PART])?;
    let hit = state.unit_life(PART);
    let member = state.life_ref(PART);
    state.resolve_independent_damage(
        state.unit_participants(HERO),
        PART,
        "hit".into(),
        combat::IndependentDamage::Plain,
        200.,
    )?;
    assert_eq!(state.units[PART].hp, 0.);
    assert!(hit.same_life(&state));
    assert!(!hit.living(&state));
    assert!(!hit.can_receive_hit(&state));
    state.settle_enemy_phases()?;
    assert_eq!(state.units[PART].hp, 300.);
    assert!(member.is_current(&state));
    assert!(!hit.same_life(&state));
    assert!(state.unit_life(PART).can_receive_hit(&state));
    Ok(())
}

fn add(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
    }
}

#[test]
fn modifier_refs_follow_slots_across_compaction_but_reject_replacements() -> Result<(), String> {
    let mut scene = scene();
    for (id, mode) in [
        ("first", StackMode::AddBySource),
        ("middle", StackMode::ReplaceGlobal),
        ("last", StackMode::AddBySource),
    ] {
        scene.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: mode,
                max_stacks: 3,
                lifetime: None,
                properties: vec![],
            },
        );
    }
    // 第一条响应移除自身、替换下一项、给末项叠层。只剩末项原来的响应可以继续。
    for (id, effects) in [
        (
            "first",
            vec![
                Effect::RemoveModifier {
                    id: "first".into(),
                    target: Target::SelfUnit,
                    from_any_source: false,
                },
                add("middle"),
                add("last"),
            ],
        ),
        (
            "middle",
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 40.,
            }],
        ),
        (
            "last",
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 7.,
            }],
        ),
    ] {
        scene.mechanics.modifier_triggers.insert(
            id.into(),
            vec![ModifierTrigger {
                event: BattleEvent::Hit,
                effects,
            }],
        );
    }
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    for unit in [HERO, OWNER] {
        state.apply_effects(
            unit,
            "apply".into(),
            &[add("first"), add("middle"), add("last")],
        )?;
    }
    let original = state.clone();
    let marks = &state.units[HERO].modifiers.instances;
    let middle = ModifierRef::capture(HERO, None, &marks[1]);
    let last = ModifierRef::capture(HERO, None, &marks[2]);
    let other = ModifierRef::capture(OWNER, None, &state.units[OWNER].modifiers.instances[1]);
    let binding = other.bind_holder(&state);
    assert!(binding.current(&state, false));
    let mut changed = state.clone();
    changed.units[OWNER].phase += 1;
    assert!(other.is_current(&changed));
    assert!(!binding.current(&changed, true));
    let mut away = state.clone();
    away.units[OWNER].absent = true;
    assert!(!binding.current(&away, true));
    assert_eq!(middle.serial(), other.serial());
    assert!(middle != other);
    state.resolve_independent_damage(
        state.unit_participants(HERO),
        OWNER,
        "hit".into(),
        combat::IndependentDamage::Plain,
        1.,
    )?;
    assert_eq!(state.units[HERO].energy, 7.);
    let replacement = ModifierRef::capture(HERO, None, &state.units[HERO].modifiers.instances[0]);
    // 中间项原位替换后，安装序号逆序，末项移位并继续叠层。
    assert!(replacement.serial() > last.serial());
    assert!(middle.id() == replacement.id());
    assert!(!middle.is_current(&state));
    assert!(replacement.is_current(&state));
    assert_eq!(last.get(&state).unwrap().state.stacks, 2);
    assert!(other.is_current(&state));
    assert!(middle.is_current(&original));
    assert!(!replacement.is_current(&original));
    assert_eq!(last.get(&original).unwrap().state.stacks, 1);
    Ok(())
}

#[test]
fn status_writes_settle_speed_and_limits_without_a_script_boundary() -> Result<(), String> {
    let mut scene = scene();
    let haste = ModifierVariable {
        id: "pace".into(),
        key: "haste".into(),
        source: Target::SelfUnit,
        holder: Target::SelfUnit,
    };
    scene.mechanics.modifier_definitions.insert(
        haste.id.clone(),
        ModifierDefinition {
            stack_mode: StackMode::ExtendBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                unit: TickUnit::Owner,
                event: BattleEvent::TurnEnd,
                ticks: 1,
            }),
            properties: vec![
                PropertyChange {
                    property: Property::conversion(Attribute::Speed),
                    value: haste.read(),
                },
                PropertyChange {
                    property: Property::MaxHpRatioAboveSpeed { threshold: 150 },
                    value: Expression::Constant { value: 0.5 },
                },
            ],
        },
    );
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    let axis = state.units[HERO].axis.unwrap();
    let panel = |s: &State<'_, StandardDamage>| (s.axes[axis].speed, s.units[HERO].health.max_hp);
    let apply = Effect::ApplyModifier {
        id: haste.id.clone(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
        options: Box::new(ModifierOptions {
            variables: vec![(haste.key.clone(), Expression::Constant { value: 0. })],
            ..Default::default()
        }),
    };
    state.apply_effect(HERO, "first".into(), &apply)?;
    let first = ModifierRef::capture(HERO, None, &state.units[HERO].modifiers.instances[0]);
    // 直接读取行动轴和生命上限，既没有效果收尾，也没有监听器帮忙刷新。
    state.set_modifier_value(
        HERO,
        "boost".into(),
        &haste,
        &Expression::Constant { value: 60. },
        false,
    )?;
    assert_eq!(panel(&state), (170., 150.));
    let refreshed = state.write_values(|batch| {
        batch.extend_modifier(first, [(haste.key.clone(), 10.)].into(), None)
    })?;
    assert!(first == refreshed.reference);
    assert_eq!(panel(&state), (120., 100.));
    state.step_modifier_clock(first)?;
    state.set_modifier_value(
        HERO,
        "boost".into(),
        &haste,
        &Expression::Constant { value: 50. },
        true,
    )?;
    assert_eq!(panel(&state), (160., 150.));
    state.step_modifier_clock(first)?;
    assert!(!first.is_current(&state));
    assert_eq!(panel(&state), (110., 100.));
    state.apply_effect(HERO, "reapply".into(), &apply)?;
    state.step_modifier_clock(first)?;
    assert_eq!(
        state.units[HERO].modifiers.instances[0]
            .state
            .remaining_ticks,
        Some(1)
    );
    Ok(())
}

#[test]
fn shared_clocks_follow_refresh_but_stack_gains_require_the_received_installation(
) -> Result<(), String> {
    for mode in [StackMode::Independent, StackMode::ReplaceBySource] {
        let mut scene = scene();
        scene.mechanics.modifier_definitions.insert(
            "mark".into(),
            ModifierDefinition {
                stack_mode: mode,
                max_stacks: 4,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                properties: vec![],
            },
        );
        let rule = MemospriteStatusLink {
            memosprite: PART,
            modifier: "mark".into(),
            direction: StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Shared,
        };
        let mut mirrors = ModifierBook::default();
        let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
        state.apply_effect(HERO, "first".into(), &add("mark"))?;
        let first = ModifierRef::capture(HERO, None, &state.units[HERO].modifiers.instances[0]);
        state.step_modifier_clock(first)?;
        state.step_modifier_clock(first)?;
        let mark = first.get(&state).unwrap();
        let key = mark.state.id;
        mirrors.receive(&rule, mark);

        state.apply_effect(HERO, "second".into(), &add("mark"))?;
        let mark = state.units[HERO].modifiers.instances.last().unwrap();
        let second = ModifierRef::capture(HERO, None, mark);
        if mode == StackMode::Independent {
            mirrors.receive(&rule, mark);
            // 即使两件同名同源，也只撤下第一件。第二件随数组前移，保留自己的时钟。
            assert_eq!(first.remove_from(&mut state, OWNER, None, |_| {}).0, 0);
            assert_eq!(first.remove_from(&mut state, HERO, None, |_| {}).0, 1);
        }
        // 替换模式下模拟镜像拒收第二次施加，沿用原来源的时钟，保留已接收的层数。
        assert!(!first.is_current(&state));
        assert!(second.is_current(&state));
        let book = &mut state.units[HERO].modifiers.book;
        let gains = book.add_existing_stacks(key, Some(HERO), 2);
        mirrors.sync_shared(&rule, Some(book), gains.as_slice());
        assert_eq!(mirrors.instances.len(), 1);
        let mirror = mirrors.instances[0].state;
        assert_eq!(mirror.remaining_ticks, Some(3));
        assert_eq!(
            mirror.stacks,
            if mode == StackMode::Independent { 3 } else { 1 }
        );
    }
    Ok(())
}

#[test]
fn same_source_dot_survives_replacement_but_not_removal() -> Result<(), String> {
    let mut scene = scene();
    scene.mechanics.modifier_definitions.insert(
        "burn".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::BaseDamageDot(Element::Fire),
                value: Expression::Constant { value: 3. },
            }],
        },
    );
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    state.apply_effect(HERO, "burn".into(), &add("burn"))?;
    let first = &state.units[HERO].modifiers.instances[0];
    let installed = ModifierRef::capture(HERO, None, first);
    let dot = DotRef::on_unit(HERO, first).unwrap();
    assert!(BreakRef::on_unit(HERO, first).is_none());

    state.apply_effect(HERO, "refresh".into(), &add("burn"))?;
    assert!(!installed.is_current(&state));
    assert!(dot.is_current(&state));
    state.resolve_dots(HERO, combat::DotTrigger::LifetimeStep(installed))?;
    assert_eq!(state.units[HERO].hp, 100.);
    state.resolve_dots(HERO, combat::DotTrigger::TurnStart)?;
    assert_eq!(state.units[HERO].hp, 97.);

    state.apply_effects(
        HERO,
        "reapply".into(),
        &[
            Effect::RemoveModifier {
                id: "burn".into(),
                target: Target::SelfUnit,
                from_any_source: false,
            },
            add("burn"),
        ],
    )?;
    assert!(!dot.is_current(&state));
    Ok(())
}

#[test]
fn lifetime_step_resolves_the_summon_book_even_with_the_same_owner_serial() -> Result<(), String> {
    let mut scene = scene();
    let mut action = scene.allies[0].actions[0].clone();
    action.kind = ActionKind::FollowUp;
    action.sp_gain = 0;
    action.energy_gain = 0.;
    scene.mechanics.traditional_summons.push(TraditionalSummon {
        id: "axis".into(),
        owner: HERO,
        speed: 80.,
        action,
    });
    scene.mechanics.modifier_definitions.insert(
        "mark".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: vec![],
        },
    );
    let step = Effect::ApplyModifier {
        id: "mark".into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
        options: Box::new(ModifierOptions {
            lifetime_step: Some(LifetimeStep::ClockOnly),
            ..Default::default()
        }),
    };
    scene.mechanics.register_trigger(Trigger {
        owner: EventId::Axis("axis".into()),
        ..Trigger::new(HERO, BattleEvent::BattleStart, vec![step])
    });

    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    state.spawn_opening_summons()?;
    state.apply_effect(HERO, "mark".into(), &add("mark"))?;
    state.dispatch(BattleEvent::BattleStart, None, None)?;
    let owner = &state.units[HERO].modifiers.instances[0];
    let summon = &state.summons[0].modifiers.instances[0];
    assert_eq!(owner.serial, summon.serial);
    assert_eq!(owner.state.remaining_ticks, Some(3));
    assert_eq!(summon.state.remaining_ticks, Some(2));
    Ok(())
}
