//! 本体 1504。TurnBasedGameData@dfdfe3337 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Ashveil_00_Ability。技能等级由组装入口校验。
use crate::{
    dynamic_scope::DynamicScope,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;

use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const SPENT: &str = "ashveil.spent";
const FOLLOW_BONUS: &str = "ashveil.follow_bonus";
const DEFENSE: &str = "ashveil.defense";
const TEAM: &str = "ashveil.team";
const INSERT_CRIT: &str = "ashveil.insert_crit";
const ATTACK: &str = "ashveil.e4";
const EARNED: &str = "ashveil.e6";

const BASIC: &str = "ashveil.basic";

const INSERT: &str = "ashveil.in_follow";
const USED: &str = "ashveil.round_used";

struct Rates {
    basic: f64,
    skill: f64,
    ultimate: f64,
    talent: f64,
    cap: u8,
    eid: u8,
    traces: Traces,
    break_damage: Option<BreakDamage>,
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    1. + 0.1 * f64::from(steps) + 0.025 * f64::from(steps.saturating_sub(5).min(4))
}
fn scoped(key: &str) -> Expr {
    Expr::ScopedVariable {
        scope: DynamicScope::Ability,
        key: key.into(),
    }
}
fn record(key: &str, value: Expr) -> Effect {
    Effect::SetScopedDynamicValue {
        scope: DynamicScope::Ability,
        key: key.into(),
        value,
    }
}
fn scope(effects: Vec<Effect>) -> Vec<Effect> {
    vec![Effect::WithDynamicScope {
        scope: DynamicScope::Ability,
        effects,
    }]
}
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn transfer() -> Vec<Effect> {
    vec![
        remove(ASHVEIL_BAIT, AllEnemies),
        apply(ASHVEIL_BAIT, AbilityTarget),
    ]
}
fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn add(a: Expr, b: Expr) -> Expr {
    Expr::Add {
        left: Box::new(a),
        right: Box::new(b),
    }
}
fn times(a: Expr, b: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(a),
        right: Box::new(n(b)),
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn enough(left: Expr, amount: f64) -> Condition {
    Condition::Compare {
        left,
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
fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
    }
}
fn follow(id: &str) -> Effect {
    Effect::RequestUniqueFollowUp {
        action: id.into(),
        inherit_primary: false,
    }
}
fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        effects,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 0,
        sp_gain: 0,
    }
}
fn repeat(count: u32, effects: Vec<Effect>) -> Effect {
    Effect::Repeat {
        count: n(f64::from(count)),
        effects,
    }
}
fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

/// 当前饲饵仍在场，或将在本次动作结束后进入下一阶段。
fn bait_present() -> Condition {
    Condition::Any {
        conditions: vec![
            has(ASHVEIL_BAIT, AllEnemies),
            Condition::PhasingEnemyHasModifier {
                id: ASHVEIL_BAIT.into(),
            },
        ],
    }
}

// 饲饵仍在时保留原目标。补位敌人也立即受到全场减防。
fn mark() -> Vec<Effect> {
    vec![
        when(
            Condition::Not {
                condition: Box::new(bait_present()),
            },
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::LowestHp,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![apply(ASHVEIL_BAIT, ContextTarget)],
            }],
        ),
        apply(DEFENSE, AllEnemies),
    ]
}

impl Rates {
    fn hit(&self, ratio: f64, stance: f64, attack_type: AttackType, target: Target) -> Vec<Effect> {
        let mut effects = vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: n(ratio),
            flat: n(0.),
            element: DamageElement::Fixed {
                element: Element::Thunder,
            },
            attack_type,
            can_crit: true,
            target,
        }];
        if let Some(break_damage) = self.break_damage.filter(|_| stance > 0.) {
            effects.push(Effect::ElementalToughness {
                amount: stance,
                element: Element::Thunder,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target,
            });
        }
        effects
    }

    // 9218–9246 只限制现有层数。六魂按每次获得量累计，消耗时保留。
    fn gain(&self, amount: Expr) -> Vec<Effect> {
        let mut effects = vec![set(
            ASHVEIL_GLUTTONY,
            Expr::Minimum {
                left: Box::new(add(var(ASHVEIL_GLUTTONY), amount.clone())),
                right: Box::new(n(f64::from(self.cap))),
            },
        )];
        if self.traces.b2 {
            effects.push(apply(FOLLOW_BONUS, SelfUnit));
        }
        if self.eid >= 6 {
            effects.push(Effect::AddModifier {
                id: EARNED.into(),
                target: SelfUnit,
                stacks: amount,
            });
        }
        effects
    }

    fn basic(&self) -> Action {
        Action {
            sp_gain: 1,
            energy_gain: 20.,
            ..action(
                BASIC,
                ActionKind::Basic,
                self.hit(self.basic, 10., AttackType::Direct, AbilityTarget),
            )
        }
    }
    fn skill(&self) -> Action {
        let mut effects = vec![Effect::Conditional {
            condition: has(ASHVEIL_BAIT, AbilityTarget),
            then_effects: vec![record("was_bait", n(1.))],
            else_effects: vec![
                record("was_bait", n(0.)),
                remove(ASHVEIL_BAIT, AllEnemies),
                apply(ASHVEIL_BAIT, AbilityTarget),
            ],
        }];
        if self.traces.b1 {
            effects.extend(self.gain(n(1.)));
        }
        effects.extend(self.hit(self.skill * 0.6, 12., AttackType::Direct, AbilityTarget));
        effects.push(energy(30.));
        effects.extend(self.hit(self.skill * 0.4, 8., AttackType::Direct, AbilityTarget));
        let mut extra = self.hit(self.skill * 0.5, 0., AttackType::Direct, AbilityTarget);
        extra.push(Effect::SkillPoints { amount: n(1.) });
        effects.push(when(enough(scoped("was_bait"), 1.), extra));
        Action {
            sp_cost: 1,
            ..action(ASHVEIL_SKILL, ActionKind::Skill, scope(effects))
        }
    }
    fn ultimate(&self, cost: f64) -> Action {
        let mut effects = transfer();
        if self.traces.b1 {
            effects.extend(self.gain(n(2.)));
        }
        if self.eid >= 4 {
            effects.push(apply(ATTACK, SelfUnit));
        }
        effects.push(repeat(
            20,
            self.hit(
                self.ultimate / 20.,
                1.5,
                AttackType::Ultimate,
                AbilityTarget,
            ),
        ));
        effects.push(when(
            bait_present(),
            vec![follow(ASHVEIL_ENHANCED_FOLLOW_UP)],
        ));
        effects.push(set(ASHVEIL_CHARGE, n(3.)));
        Action {
            energy_cost: cost,
            energy_gain: 5.,
            ..action(ASHVEIL_ULTIMATE, ActionKind::Ultimate, effects)
        }
    }
    fn insert(&self, enhanced: bool) -> Action {
        let mut effects = vec![];
        if self.traces.b1 {
            effects.push(apply(INSERT, SelfUnit));
        }
        if !enhanced {
            effects.push(set(ASHVEIL_CHARGE, add(var(ASHVEIL_CHARGE), n(-1.))));
        }
        let hit = self.hit(self.talent / 10., 0.5, AttackType::Insert, AbilityTarget);
        effects.extend(hit.clone());
        effects.extend([energy(5.), repeat(9, hit)]);
        if enhanced {
            effects.push(record(SPENT, n(0.)));
            let mut consume = vec![
                record(USED, n(1.)),
                set(ASHVEIL_GLUTTONY, add(var(ASHVEIL_GLUTTONY), n(-4.))),
                record(SPENT, add(scoped(SPENT), n(4.))),
            ];
            if self.traces.b2 {
                consume.push(apply(FOLLOW_BONUS, SelfUnit));
            }
            consume.push(repeat(
                10,
                self.hit(self.ultimate / 20., 0., AttackType::Insert, ContextTarget),
            ));
            // 每轮锁定一名饲饵，死亡后下一轮才换目标。每轮最多击杀一人补一层。
            effects.push(repeat(
                (u32::from(self.cap) - 1) / 3,
                vec![
                    record(USED, n(0.)),
                    when(
                        enough(var(ASHVEIL_GLUTTONY), 4.),
                        vec![Effect::WithTargets {
                            selection: TargetSelection::new(TargetSide::Opposing),
                            effects: vec![when(
                                all(vec![
                                    has(ASHVEIL_BAIT, ContextTarget),
                                    Condition::Not {
                                        condition: Box::new(enough(scoped(USED), 1.)),
                                    },
                                ]),
                                consume,
                            )],
                        }],
                    ),
                ],
            ));
        }
        effects.push(Effect::AttackFinish);
        if self.traces.b1 {
            effects.push(remove(INSERT, SelfUnit));
        }
        effects.extend(self.gain(n(2.)));
        if enhanced && self.eid >= 2 {
            effects.push(when(
                enough(scoped(SPENT), 4.),
                self.gain(Expr::Floor {
                    value: Box::new(times(scoped(SPENT), 0.35)),
                }),
            ));
        }
        if enhanced {
            action(
                ASHVEIL_ENHANCED_FOLLOW_UP,
                ActionKind::FollowUp,
                scope(effects),
            )
        } else {
            action(ASHVEIL_FOLLOW_UP, ActionKind::FollowUp, effects)
        }
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let eid = input.eidolons;
    let e3 = u8::from(eid >= 3);
    let e5 = 2 * u8::from(eid >= 5);
    let r = Rates {
        basic: 0.4 + 0.1 * f64::from(input.levels.basic + e3),
        skill: growth(input.levels.skill + e5),
        ultimate: 2. * growth(input.levels.ultimate + 2 * e3),
        talent: growth(input.levels.talent + e5),
        cap: if eid >= 2 { 18 } else { 12 },
        eid,
        traces: input.traces,
        break_damage: input.break_damage,
    };
    let m = &mut scene.mechanics;
    let unit = &mut scene.allies[index];
    let owner = &input.owner;
    let mut modifiers: BTreeMap<String, ModifierDefinition> = BTreeMap::new();

    if r.traces.b1 {
        modifiers.insert(INSERT.into(), status(vec![]));
    }
    modifiers.insert(ASHVEIL_BAIT.into(), status(vec![]));
    let mut defense = vec![bonus(Property::DefenseReductionTaken, r.skill * 0.2)];
    if eid >= 1 {
        defense.extend([
            bonus(Property::Vulnerability, 0.24),
            bonus(Property::VulnerabilityBelowHalf, 0.12),
        ]);
    }
    if eid >= 6 {
        defense.push(bonus(Property::Bonus(Attribute::Resistance), -0.2));
        modifiers.insert(
            EARNED.into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 30,
                ..status(vec![bonus(Property::DamageBonus, 0.04)])
            },
        );
    }
    modifiers.insert(DEFENSE.into(), status(defense));
    if eid >= 4 {
        modifiers.insert(
            ATTACK.into(),
            ModifierDefinition {
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                ..status(vec![bonus(Property::AttackAddedRatio, 0.4)])
            },
        );
    }

    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: input.owner.clone(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };

    let mut opening = vec![];
    let mut cleanup = vec![
        remove(ASHVEIL_BAIT, AllEnemies),
        remove(DEFENSE, AllEnemies),
    ];
    if r.traces.b2 {
        modifiers.insert(
            FOLLOW_BONUS.into(),
            status(vec![PropertyChange {
                property: Property::InsertDamageBonus,
                value: add(n(0.8), times(var(ASHVEIL_GLUTTONY), 0.1)),
            }]),
        );
        opening.push(apply(FOLLOW_BONUS, SelfUnit));
    }
    if r.traces.b3 {
        modifiers.insert(TEAM.into(), status(vec![bonus(Property::CritDamage, 0.4)]));
        modifiers.insert(
            INSERT_CRIT.into(),
            status(vec![bonus(Property::InsertCritDamage, 0.8)]),
        );
        opening.push(apply(INSERT_CRIT, AllAllies));
        // 忆灵从主人继承面板暴伤。
        for row in [BattleRow::Front, BattleRow::Back] {
            opening.push(Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::RosterRow(row),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![apply(TEAM, ContextTarget)],
            });
        }

        cleanup.extend([remove(TEAM, AllAllies), remove(INSERT_CRIT, AllAllies)]);
    }
    opening.extend(mark());
    let revive = opening.clone();
    if input.technique {
        opening.extend(r.hit(1., 0., AttackType::Maze, AllEnemies));
    }
    let mut defeated = mark();
    if r.traces.b1 {
        defeated.push(when(has(INSERT, SelfUnit), r.gain(n(1.))));
    }
    // 按整次攻击的命中记录判断，击杀后饲饵转移不改变本次判定。

    let mut triggers = vec![
        trigger(BattleEvent::BattleStart, None, opening),
        trigger(BattleEvent::WaveStart, None, mark()),
        trigger(BattleEvent::EnemyReinforced, None, mark()),
        trigger(BattleEvent::EnemyPhaseChanged, None, mark()),
        trigger(BattleEvent::EnemyDefeated, None, defeated),
        trigger(
            BattleEvent::AttackCompleted,
            None,
            vec![when(
                Condition::TeammateAttackHitModifier {
                    id: ASHVEIL_BAIT.into(),
                },
                vec![
                    Effect::Energy {
                        amount: 8.,
                        target: SelfUnit,
                    },
                    when(
                        all(vec![enough(var(ASHVEIL_CHARGE), 1.), bait_present()]),
                        vec![follow(ASHVEIL_FOLLOW_UP)],
                    ),
                ],
            )],
        ),
        trigger(BattleEvent::Death, Some(owner), cleanup),
        trigger(BattleEvent::Revive, Some(owner), revive),
    ];
    if r.traces.b3 {
        triggers.push(trigger(
            BattleEvent::MemospriteEnter,
            None,
            vec![apply(INSERT_CRIT, Target::EventTarget)],
        ));
    }
    let variables = BTreeMap::from([
        (
            ASHVEIL_CHARGE.to_owned(),
            if input.technique { 3. } else { 2. },
        ),
        (ASHVEIL_GLUTTONY.to_owned(), 0.),
    ]);
    if m.ultimate_resources.contains_key(owner)
        || m.enemy_target_modifiers.contains_key(owner)
        || modifiers
            .keys()
            .any(|k| m.modifier_definitions.contains_key(k) || m.status_rules.contains_key(k))
        || m.dynamic_values
            .get(owner)
            .is_some_and(|v| variables.keys().any(|k| v.contains_key(k)))
    {
        return Err(format!("conflicting Ashveil rules for {owner:?}"));
    }
    m.enemy_target_modifiers.insert(
        owner.clone(),
        [
            BASIC,
            ASHVEIL_SKILL,
            ASHVEIL_ULTIMATE,
            ASHVEIL_FOLLOW_UP,
            ASHVEIL_ENHANCED_FOLLOW_UP,
        ]
        .into_iter()
        .map(|id| (id.into(), ASHVEIL_BAIT.into()))
        .collect(),
    );
    m.dynamic_values
        .entry(owner.clone())
        .or_default()
        .extend(variables);
    m.modifier_definitions.extend(modifiers);
    m.triggers.extend(triggers);
    unit.actions = vec![
        r.basic(),
        r.skill(),
        r.ultimate(unit.max_energy),
        r.insert(false),
        r.insert(true),
    ];
    Ok(())
}
