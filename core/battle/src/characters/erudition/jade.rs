//! 4.7 dfdfe3337 Avatar_Jade_00_Ability，131401–131407 与 Avatar_Jade_00_ComplexSkillAI。
use crate::{
    characters::attack_hit,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, SelfUnit};

const SKILL: &str = "jade.skill";
const TECH: &str = "jade.technique";
pub(crate) const CHARGE: &str = "jade.charge";
const FOLLOW_UP_COST: f64 = 8.;
const ENHANCED: &str = "jade.enhanced";
const PAWN: &str = "jade.pawn";
const CONTRACT: &str = "jade.contract";
const EXTERNAL: &str = "jade.external_contract";
const COLLECTOR: &str = "jade.collector";
const OWN: &str = "jade.self_collector";
const E1: &str = "jade.e1";
const E2: &str = "jade.e2";
const E4: &str = "jade.e4";
const QUANTUM: DamageElement = DamageElement::Fixed {
    element: Element::Quantum,
};

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target: SelfUnit,
        value,
    }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}
fn at_least(key: &str, amount: f64) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison: Comparison::GreaterEqual,
        right: n(amount),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties,
                max_stacks,
                lifetime,
                burn_ratio: None,
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
            },
            None,
        )
        .map_err(|id| format!("conflicting Jade modifier {id}"))
}

fn pawn(input: &CharacterBuild, amount: f64) -> Vec<Effect> {
    let mut effects = vec![
        Effect::AddModifier {
            id: PAWN.into(),
            target: SelfUnit,
            stacks: n(amount),
        },
        set(
            PAWN,
            Expr::Minimum {
                left: add(var(PAWN), n(amount)).into(),
                right: n(50.).into(),
            },
        ),
    ];
    if input.eidolons >= 2 {
        effects.push(when(
            Condition::All {
                conditions: vec![at_least(PAWN, 15.), not(has(E2, SelfUnit))],
            },
            vec![apply(E2, SelfUnit)],
        ));
    }
    effects
}

// 本体与后台共用满八追击。解控、恢复选敌或上一轮追击结束后复查余额。
pub(crate) fn charged_watch() -> (Condition, PersistentResponse) {
    (
        at_least(CHARGE, FOLLOW_UP_COST),
        PersistentResponse::FollowUp {
            action: JADE_FOLLOW_UP.into(),
        },
    )
}

// 保留原事件内的申请顺序，与持续监听共用同一份排队请求。
pub(crate) fn request_follow_up() -> Effect {
    when(
        Condition::All {
            conditions: vec![
                at_least(CHARGE, FOLLOW_UP_COST),
                Condition::HasSelectableEnemy,
                Condition::CanFollowUp,
            ],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: JADE_FOLLOW_UP.into(),
            inherit_primary: false,
        }],
    )
}

pub(crate) fn spend_charge() -> Effect {
    set(CHARGE, add(var(CHARGE), n(-FOLLOW_UP_COST)))
}

fn charge(collector: bool, own: bool, eid: u8) -> Effect {
    let count = Expr::Event {
        field: EventValue::TargetCount,
    };
    let mut gain = count.clone();
    if collector && eid >= 1 {
        gain = Expr::Maximum {
            left: gain.into(),
            right: n(3.).into(),
        };
    }
    // 自身收债人每人额外一点，一魂按原始命中人数补足。
    if own && collector {
        gain = add(gain, count.clone());
    }
    when(
        Condition::Compare {
            left: count,
            comparison: Comparison::Greater,
            right: n(0.),
        },
        vec![set(CHARGE, add(var(CHARGE), gain)), request_follow_up()],
    )
}

fn additional(ratio: f64) -> Effect {
    Effect::ForEachAttackTarget {
        effects: vec![Effect::AdditionalDamage {
            from_context: false,
            scale: Scale::Attack,
            ratio: n(ratio),
            flat: n(0.),
            element: QUANTUM,
            attack_type: AttackType::Pursued,
            can_crit: true,
            target: ContextTarget,
            counts_as_hit: false,
        }],
    }
}

fn hit(
    input: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    amount: f64,
) -> Vec<Effect> {
    attack_hit(
        Element::Quantum,
        target,
        attack_type,
        n(ratio),
        amount,
        input.break_damage.filter(|_| amount > 0.),
    )
}

fn follow(input: &CharacterBuild, base: f64, extra: f64) -> Action {
    let mut effects = vec![spend_charge()];
    if input.eidolons >= 1 {
        effects.push(apply(E1, SelfUnit));
    }
    effects.extend(pawn(input, 5.));
    let split = |ratio: f64, first: f64, last: f64| {
        let mut hits = vec![Effect::Repeat {
            count: n(4.),
            effects: hit(
                input,
                AllEnemies,
                AttackType::Insert,
                ratio * first,
                10. * first,
            ),
        }];
        hits.extend(hit(
            input,
            AllEnemies,
            AttackType::Insert,
            ratio * last,
            10. * last,
        ));
        hits
    };
    let mut enhanced = vec![set(ENHANCED, add(var(ENHANCED), n(-1.)))];
    enhanced.extend(split(base + extra, 0.1, 0.6));
    effects.push(Effect::Conditional {
        condition: at_least(ENHANCED, 1.),
        then_effects: enhanced,
        else_effects: split(base, 0.15, 0.4),
    });
    if input.eidolons >= 1 {
        effects.push(remove(E1, SelfUnit));
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: JADE_FOLLOW_UP.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 10.,
        effects,
    }
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    1. + 0.1 * f64::from(steps) + 0.025 * f64::from(steps.saturating_sub(5).min(4))
}

fn actions(input: &CharacterBuild, talent: f64) -> Vec<Action> {
    let e5 = u8::from(input.eidolons >= 5);
    let ult = growth(input.levels.ultimate + 2 * e5);
    let splash = 0.12 + 0.03 * f64::from(input.levels.basic + e5);
    let mut basic = hit(input, AbilityTarget, AttackType::Direct, 3. * splash, 10.);
    basic.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(input, ContextTarget, AttackType::Direct, splash, 5.),
    });
    basic.push(Effect::AttackFinish);
    let mut ultimate = vec![set(ENHANCED, n(2.))];
    if input.eidolons >= 4 {
        ultimate.push(apply(E4, SelfUnit));
    }
    ultimate.extend(hit(input, AllEnemies, AttackType::Ultimate, 1.2 * ult, 20.));
    ultimate.push(Effect::AttackFinish);
    let mut other = vec![apply(EXTERNAL, SelfUnit), apply(COLLECTOR, AbilityTarget)];
    if input.eidolons >= 6 {
        other.push(apply(OWN, SelfUnit));
    }
    let skill = vec![
        apply(CONTRACT, SelfUnit),
        Effect::Conditional {
            condition: has(CONTRACT, AbilityTarget),
            then_effects: vec![apply(OWN, SelfUnit)],
            else_effects: other,
        },
    ];
    let mut actions = vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 30.,
            effects: skill,
        },
        Action {
            id: JADE_BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: basic,
        },
        Action {
            id: JADE_ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 140.,
            energy_gain: 5.,
            effects: ultimate,
        },
        follow(input, 0.6 * talent, 0.4 * ult),
    ];
    if input.technique {
        let mut effects = hit(input, AllEnemies, AttackType::Maze, 0.5, 0.);
        effects.push(Effect::AttackFinish);
        effects.extend(pawn(input, 15.));
        actions.push(Action {
            id: TECH.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects,
        });
    }
    actions
}

fn statuses(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    talent: f64,
) -> Result<(), String> {
    let mut pawn_bonus = vec![bonus(Property::CritDamage, 0.012 * talent)];
    if input.traces.b3 {
        pawn_bonus.push(bonus(Property::AttackAddedRatio, 0.005));
    }
    status(scene, PAWN, pawn_bonus, 50, None)?;
    // 契约由翡翠的回合计时，队友的收债人标记在其死亡时先移除。
    let clock = Some(Lifetime {
        event: BattleEvent::TurnStart,
        unit: TickUnit::Owner,
        ticks: 3,
    });
    status(
        scene,
        CONTRACT,
        vec![bonus(Property::Restrict(Permission::Skill), 1.)],
        1,
        clock.clone(),
    )?;
    status(scene, EXTERNAL, vec![], 1, clock.clone())?;
    status(
        scene,
        COLLECTOR,
        vec![bonus(Property::Bonus(Attribute::Speed), 30.)],
        1,
        Some(Lifetime {
            event: BattleEvent::Death,
            unit: TickUnit::Owner,
            ticks: 1,
        }),
    )?;
    let mut own = vec![];
    if input.eidolons >= 6 {
        own.push(bonus(
            Property::ElementResistancePenetration(Element::Quantum),
            0.2,
        ));
    }
    status(scene, OWN, own, 1, clock)?;
    if input.eidolons >= 1 {
        status(
            scene,
            E1,
            vec![bonus(Property::InsertDamageBonus, 0.32)],
            1,
            None,
        )?;
    }
    if input.eidolons >= 2 {
        status(
            scene,
            E2,
            vec![bonus(Property::Bonus(Attribute::CritRate), 0.18)],
            1,
            None,
        )?;
    }
    if input.eidolons >= 4 {
        status(
            scene,
            E4,
            vec![bonus(Property::Bonus(Attribute::DefenseIgnore), 0.12)],
            1,
            Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
        )?;
    }
    Ok(())
}

fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    own: bool,
    action: Option<&str>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
        action: action.map(str::to_owned),
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    });
}

fn contracts(scene: &mut CharacterSetup<'_>, input: &CharacterBuild, ratio: f64) {
    let clear = vec![
        remove(CONTRACT, SelfUnit),
        remove(EXTERNAL, SelfUnit),
        remove(OWN, SelfUnit),
        remove(COLLECTOR, AllAllies),
    ];
    listen(scene, BattleEvent::Death, true, None, clear.clone());
    listen(scene, BattleEvent::Revive, true, None, clear.clone());
    for event in [BattleEvent::Death, BattleEvent::MemospriteExit] {
        listen(
            scene,
            event,
            false,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![has(EXTERNAL, SelfUnit), not(has(COLLECTOR, AllAllies))],
                },
                clear.clone(),
            )],
        );
    }
    listen(
        scene,
        BattleEvent::TurnStart,
        true,
        None,
        vec![when(
            not(has(CONTRACT, SelfUnit)),
            vec![remove(COLLECTOR, AllAllies)],
        )],
    );
    let eid = input.eidolons;
    listen(
        scene,
        BattleEvent::AttackCompleted,
        false,
        None,
        vec![when(
            has(COLLECTOR, EventSource),
            vec![
                Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 0.02 },
                    minimum_hp: 1.,
                    target: EventSource,
                },
                additional(ratio),
                charge(true, false, eid),
            ],
        )],
    );
    // 自身收债人在天赋追击后仍结算附伤。自身充能仅来自普攻、终结技和开场秘技。
    listen(
        scene,
        BattleEvent::AttackCompleted,
        true,
        None,
        vec![when(has(OWN, SelfUnit), vec![additional(ratio)])],
    );
    for action in [JADE_BASIC, JADE_ULTIMATE] {
        listen(
            scene,
            BattleEvent::AttackCompleted,
            true,
            Some(action),
            vec![Effect::Conditional {
                condition: has(OWN, SelfUnit),
                then_effects: vec![charge(true, true, eid)],
                else_effects: vec![charge(false, true, eid)],
            }],
        );
    }
    if input.technique {
        listen(
            scene,
            BattleEvent::AttackCompleted,
            true,
            Some(TECH),
            vec![charge(false, true, eid)],
        );
    }
}

// 补位时会遍历全部敌人。入场记录随敌方实例保留，各翡翠独立计数，清除状态后仍有效。
fn pawn_on_entry(owner: &str, input: &CharacterBuild) -> Effect {
    let key = format!("jade.seen/{owner}");
    let unseen = Condition::Compare {
        left: Expr::TargetVariable {
            target: ContextTarget,
            key: key.clone(),
            default: 0.,
        },
        comparison: Comparison::Equal,
        right: n(0.),
    };
    let mut enter = vec![Effect::SetDynamicValue {
        key,
        target: ContextTarget,
        value: n(1.),
    }];
    enter.extend(pawn(input, 1.));
    Effect::WithTargets {
        // OnEnterBattle 的 AllEnemyWithUnSelectable 与后续创建事件都按入场实例计数。
        selection: TargetSelection {
            area: TargetArea::AllIncludingUnselectable,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![when(unseen, enter)],
    }
}

fn passive(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) {
    let mut opening = vec![];
    if input.traces.b2 {
        opening.push(Effect::Advance {
            fraction: 0.5,
            target: SelfUnit,
        });
    }
    if input.technique {
        opening.push(Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some(TECH.into()),
            target: SelfUnit,
        });
    }
    if !opening.is_empty() {
        listen(scene, BattleEvent::BattleStart, false, None, opening);
    }
    for event in [BattleEvent::WaveStart, BattleEvent::EnemyReinforced] {
        let mut effects = vec![];
        if input.traces.b1 {
            effects.push(pawn_on_entry(scene.owner(), input));
        }
        effects.push(request_follow_up());
        listen(scene, event, false, None, effects);
    }
    if input.traces.b1 {
        let enter_turn = when(
            Condition::Any {
                conditions: vec![has(COLLECTOR, EventSource), has(OWN, EventSource)],
            },
            pawn(input, 3.),
        );
        listen(scene, BattleEvent::TurnStart, false, None, vec![enter_turn]);
    }
    // 保留与其他阶段响应的先后顺序，回合间的余额由持续监听复查。
    listen(
        scene,
        BattleEvent::EnemyPhaseChanged,
        false,
        None,
        vec![request_follow_up()],
    );
    let (condition, response) = charged_watch();
    scene.add_persistent_listener(condition, response);
}

fn targeting(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let mut weights = std::collections::BTreeMap::new();
    for (index, unit) in scene.participants() {
        if scene.line_row(index) != Some(BattleRow::Front) {
            continue;
        }
        let id = &unit.id;
        let Some(s) = team.scores.get(id) else {
            // 缺少标签时优先队友，同分沿用引擎的攻击力排序。
            if index == scene.index() {
                weights.insert(id.clone(), -1.);
            }
            continue;
        };
        let weight = s.max_skill_tag_weight;
        if !(0.0..=6.0).contains(&weight) {
            return Err(format!("unsupported Jade skill tag for {id}"));
        }
        let factor = match s.damage_carry {
            0.0..=0.5 => 0.01,
            1.0..=2.0 => 1.,
            _ => return Err(format!("unsupported Jade DamageCarry for {id}")),
        };
        let mut score = (10. + weight * 590. / 6.) * factor;
        if index == scene.index() {
            score = if input.eidolons >= 6 {
                0.01
            } else {
                score * 0.001
            };
        }
        weights.insert(id.clone(), score);
    }
    scene.set_ally_target(SKILL, Some(weights));
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let e3 = 2 * u8::from(input.eidolons >= 3);
    let talent = growth(input.levels.talent + e3);
    let skill = 0.05 + 0.1 * growth(input.levels.skill + e3);
    targeting(scene, input, team)?;
    for key in [CHARGE, ENHANCED, PAWN] {
        if scene.set_value(key.into(), 0.).is_some() {
            return Err(format!("conflicting Jade resource {key}"));
        }
    }
    statuses(scene, input, talent)?;
    contracts(scene, input, skill);
    passive(scene, input);
    scene.set_actions(actions(input, talent));
    Ok(())
}
