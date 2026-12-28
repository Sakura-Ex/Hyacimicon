//! 4.8.0 1d1c113d0 Avatar_Jade_00_Ability，131401–131407 与 Avatar_Jade_00_ComplexSkillAI。
pub(crate) mod generated_ai;
use crate::{
    content::characters::attack_hit,
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, SelfUnit};

/// 本体与后台共用的动作键。公开编号沿用原名，供回放与动作查询使用。
/// @ai Skill01
pub(crate) const BASIC: ActionKey = ActionKey::new("jade.basic");
/// @ai Skill03
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("jade.ultimate");
pub(crate) const FOLLOW_UP: ActionKey = ActionKey::new("jade.follow_up");
/// @ai Skill02
const SKILL: ActionKey = ActionKey::new("jade.skill");
const TECH: ActionKey = ActionKey::new("jade.technique");

/// 翡翠本体与后台形态共用的普攻编号。
pub const JADE_BASIC: &str = BASIC.name();
/// 翡翠本体与后台形态共用的终结技编号。
pub const JADE_ULTIMATE: &str = ULTIMATE.name();
/// 翡翠本体与后台形态共用的天赋追击编号。
pub const JADE_FOLLOW_UP: &str = FOLLOW_UP.name();

/// 天赋充能、剩余强化次数和当票计数在两种形态占用相同的本地槽号。
pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "jade.charge");
pub(crate) const ENHANCED: VariableKey = VariableKey::new(1, "jade.enhanced");
pub(crate) const PAWN: VariableKey = VariableKey::new(2, "jade.pawn");
const FOLLOW_UP_COST: f64 = 8.;

/// 当票状态承载属性增益，计数槽记录达到二魂阈值的时机。
const PAWN_BUFF: ModifierKey = ModifierKey::new(PAWN.name());
const CONTRACT: ModifierKey = ModifierKey::new("jade.contract");
const EXTERNAL: ModifierKey = ModifierKey::new("jade.external_contract");
const COLLECTOR: ModifierKey = ModifierKey::new("jade.collector");
const OWN: ModifierKey = ModifierKey::new("jade.self_collector");
const E1: ModifierKey = ModifierKey::new("jade.e1");
const E2: ModifierKey = ModifierKey::new("jade.e2");
const E4: ModifierKey = ModifierKey::new("jade.e4");
const QUANTUM: DamageElement = DamageElement::Fixed {
    element: Element::Quantum,
};

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn has(id: ModifierKey, target: Target) -> Condition {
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
fn at_least(key: VariableKey, amount: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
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
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: ModifierKey, target: Target) -> Effect {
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
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks,
                lifetime,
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
            id: PAWN_BUFF.into(),
            target: SelfUnit,
            stacks: n(amount),
        },
        PAWN.set(Expr::Minimum {
            left: add(PAWN.read(), n(amount)).into(),
            right: n(50.).into(),
        }),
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

/// 本体与后台共用满八追击。解控、恢复选敌或上一轮追击结束后复查余额。
pub(crate) fn charged_watch() -> (Condition, PersistentResponse) {
    (
        at_least(CHARGE, FOLLOW_UP_COST),
        PersistentResponse::FollowUp {
            action: FOLLOW_UP.into(),
        },
    )
}

/// 保留原事件内的申请顺序，与持续监听共用同一份排队请求。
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
            action: FOLLOW_UP.into(),
            inherit_primary: false,
        }],
    )
}

/// 实际出手时扣除八点充能，保留排队期间累积的余额。
pub(crate) fn spend_charge() -> Effect {
    CHARGE.set(add(CHARGE.read(), n(-FOLLOW_UP_COST)))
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
        vec![CHARGE.set(add(CHARGE.read(), gain)), request_follow_up()],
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
    let mut enhanced = vec![ENHANCED.set(add(ENHANCED.read(), n(-1.)))];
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
        id: FOLLOW_UP.into(),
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
    let mut ultimate = vec![ENHANCED.set(n(2.))];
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
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: basic,
        },
        Action {
            id: generated_ai::ULT.into(),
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
    status(scene, PAWN_BUFF, pawn_bonus, 50, None)?;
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
    action: Option<ActionKey>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
        action: action.map(String::from),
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
        Effect::RevokeModifier {
            id: COLLECTOR.into(),
        },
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
            vec![Effect::RevokeModifier {
                id: COLLECTOR.into(),
            }],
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
    for action in [BASIC, ULTIMATE] {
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

fn passive(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) {
    if input.traces.b2 {
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![Effect::Advance {
                fraction: 0.5,
                target: SelfUnit,
            }],
        );
    }
    if input.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECH.into()),
                target: SelfUnit,
            }],
        );
    }
    // 当票跟随入场实例发放，追击仍在开波、补位和阶段恢复时申请。
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        listen(scene, event, false, None, vec![request_follow_up()]);
    }
    if input.traces.b1 {
        listen(
            scene,
            BattleEvent::EnemyEntered,
            false,
            None,
            pawn(input, 1.),
        );
        let enter_turn = when(
            Condition::Any {
                conditions: vec![has(COLLECTOR, EventSource), has(OWN, EventSource)],
            },
            pawn(input, 3.),
        );
        listen(scene, BattleEvent::TurnStart, false, None, vec![enter_turn]);
    }
    let (condition, response) = charged_watch();
    scene.add_persistent_listener(condition, response);
}

/// 本体和后台共用 Add01_Jade_BPSkillSelect。取技能标签的最高权重，
/// 再按 DamageCarry 分段乘算。赛季标签可超过 2，传给翡翠的曲线时限制到上端点。
pub(crate) fn collector_score(input: &AllyScore) -> Option<f64> {
    if !input.damage_carry.is_finite() {
        return None;
    }
    generated_ai::collector_score(&AllyScore {
        damage_carry: input.damage_carry.min(2.),
        ..*input
    })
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
        let id = unit.id;
        let s = team.scores.get(&id).copied().unwrap_or_default();
        let score = collector_score(&s)
            .ok_or_else(|| format!("unsupported Jade AI inputs for {id:?}: {s:?}"))?;
        weights.insert(
            id,
            generated_ai::adjust(score, index == scene.index(), input.eidolons >= 6),
        );
    }
    scene.set_ally_target(SKILL.name(), Some(weights));
    generated_ai::install(scene, input.eidolons >= 6);
    Ok(())
}

/// 为前台翡翠登记动作、契约、充能与当票，自动选人使用队伍提供的评分。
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
        scene.set_variable(key, 0.)?;
    }
    statuses(scene, input, talent)?;
    contracts(scene, input, skill);
    passive(scene, input);
    scene.set_insert_ability_priority(FOLLOW_UP.name(), InsertAbilityPriority::Attack);
    scene.set_actions(actions(input, talent));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jade_collector_uses_both_closed_bands_and_rejects_the_gap() {
        let score = |max_skill_tag_weight, damage_carry| {
            collector_score(&AllyScore {
                max_skill_tag_weight,
                damage_carry,
                ..Default::default()
            })
        };
        assert_eq!(score(0., 0.5), Some(0.1));
        assert_eq!(score(6., 0.5), Some(6.));
        assert_eq!(score(3., 1.), Some(305.));
        assert_eq!(score(6., 2.), Some(600.));
        for (tag, carry) in [
            (1., 0.51),
            (1., 0.99),
            (6.1, 1.),
            (-0.1, 0.),
            (1., f64::NAN),
        ] {
            assert_eq!(score(tag, carry), None);
        }
    }
}
