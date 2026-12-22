//! 本体 1504。TurnBasedGameData@dfdfe3337 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Ashveil_00_Ability。技能等级由组装入口校验。
use crate::{
    characters::{n, set, var},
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
pub(crate) const FOLLOW_BONUS: &str = "ashveil.follow_bonus";
const DEFENSE: &str = "ashveil.defense";
const TEAM: &str = "ashveil.team";
const INSERT_CRIT: &str = "ashveil.insert_crit";
const ATTACK: &str = "ashveil.e4";
const EARNED: &str = "ashveil.e6";
const BASIC: &str = "ashveil.basic";
const INSERT: &str = "ashveil.in_follow";
const USED: &str = "ashveil.round_used";

pub(crate) struct Rules<'a> {
    pub input: &'a CharacterBuild,
    pub cap: u8,
    pub gain_on_cast: bool,
    /// 追击增伤的基础值和每层加成。未解锁时，获得和消耗婪酣都跳过刷新。
    pub follow_bonus: Option<(f64, f64)>,
    pub insert_crit: Option<f64>,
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

pub(crate) fn scope(effects: Vec<Effect>) -> Vec<Effect> {
    vec![Effect::WithDynamicScope {
        scope: DynamicScope::Ability,
        effects,
    }]
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn transfer() -> [Effect; 2] {
    [
        remove(ASHVEIL_BAIT, AllEnemies),
        apply(ASHVEIL_BAIT, AbilityTarget),
    ]
}

fn add(a: Expr, b: Expr) -> Expr {
    Expr::Add {
        left: Box::new(a),
        right: Box::new(b),
    }
}

pub(crate) fn times(a: Expr, b: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(a),
        right: Box::new(n(b)),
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

pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

pub(crate) fn apply(id: &str, target: Target) -> Effect {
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

pub(crate) fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

pub(crate) fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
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

pub(crate) fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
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

pub(crate) fn repeat(count: u32, effects: Vec<Effect>) -> Effect {
    Effect::Repeat {
        count: n(f64::from(count)),
        effects,
    }
}

pub(crate) fn energy(amount: f64) -> Effect {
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
pub(crate) fn mark() -> Vec<Effect> {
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

pub(crate) fn reset_spent() -> Effect {
    record(SPENT, n(0.))
}

pub(crate) fn record_spent() -> Effect {
    record(SPENT, add(scoped(SPENT), n(4.)))
}

pub(crate) fn can_spend() -> Condition {
    enough(var(ASHVEIL_GLUTTONY), 4.)
}

pub(crate) fn spend_four() -> Effect {
    set(ASHVEIL_GLUTTONY, add(var(ASHVEIL_GLUTTONY), n(-4.)))
}

impl Rules<'_> {
    pub(crate) fn hit(
        &self,
        ratio: f64,
        stance: f64,
        attack_type: AttackType,
        target: Target,
    ) -> Vec<Effect> {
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
        if let Some(break_damage) = self.input.break_damage.filter(|_| stance > 0.) {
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

    // 上限只限制现有层数。六魂按每次获得量累计，消耗时保留。
    pub(crate) fn gain(&self, amount: f64) -> Vec<Effect> {
        self.gain_layers(n(amount))
    }

    fn gain_layers(&self, amount: Expr) -> Vec<Effect> {
        let mut effects = vec![set(
            ASHVEIL_GLUTTONY,
            Expr::Minimum {
                left: Box::new(add(var(ASHVEIL_GLUTTONY), amount.clone())),
                right: Box::new(n(f64::from(self.cap))),
            },
        )];
        if self.follow_bonus.is_some() {
            effects.push(apply(FOLLOW_BONUS, SelfUnit));
        }
        if self.input.eidolons >= 6 {
            effects.push(Effect::AddModifier {
                id: EARNED.into(),
                target: SelfUnit,
                stacks: amount,
            });
        }
        effects
    }

    pub(crate) fn refund(&self) -> Effect {
        when(
            enough(scoped(SPENT), 4.),
            self.gain_layers(Expr::Floor {
                value: Box::new(times(scoped(SPENT), 0.35)),
            }),
        )
    }

    pub(crate) fn skill(&self, main: f64, extra: f64, sp_cost: u8) -> Action {
        // 在转移前记录旧饲饵。第一段后回能，第二段后才判定附伤与返还。
        let mut new_bait = vec![record("was_bait", n(0.))];
        new_bait.extend(transfer());
        let mut effects = vec![Effect::Conditional {
            condition: has(ASHVEIL_BAIT, AbilityTarget),
            then_effects: vec![record("was_bait", n(1.))],
            else_effects: new_bait,
        }];
        if self.gain_on_cast {
            effects.extend(self.gain(1.));
        }
        effects.extend(self.hit(main * 0.6, 12., AttackType::Direct, AbilityTarget));
        effects.push(energy(30.));
        effects.extend(self.hit(main * 0.4, 8., AttackType::Direct, AbilityTarget));
        let mut bonus_hit = self.hit(extra, 0., AttackType::Direct, AbilityTarget);
        if sp_cost > 0 {
            bonus_hit.push(Effect::SkillPoints {
                amount: n(f64::from(sp_cost)),
            });
        }
        effects.push(when(enough(scoped("was_bait"), 1.), bonus_hit));
        Action {
            sp_cost,
            ..action(ASHVEIL_SKILL, ActionKind::Skill, scope(effects))
        }
    }

    pub(crate) fn ultimate(
        &self,
        mut effects: Vec<Effect>,
        cost: f64,
        ratio: f64,
        stance: f64,
        target: Target,
    ) -> Action {
        if self.gain_on_cast {
            effects.extend(self.gain(2.));
        }
        if self.input.eidolons >= 4 {
            effects.push(apply(ATTACK, SelfUnit));
        }
        effects.push(repeat(
            20,
            self.hit(ratio / 20., stance, AttackType::Ultimate, target),
        ));
        effects.push(when(
            bait_present(),
            vec![follow(ASHVEIL_ENHANCED_FOLLOW_UP)],
        ));
        effects.push(set(ASHVEIL_CHARGE, n(3.)));
        Action {
            energy_cost: cost,
            ..action(ASHVEIL_ULTIMATE, ActionKind::Ultimate, effects)
        }
    }

    pub(crate) fn follow_hits(
        &self,
        ratio: f64,
        energy_gain: f64,
        spend_charge: bool,
    ) -> Vec<Effect> {
        let mut effects = vec![];
        if spend_charge {
            effects.push(set(ASHVEIL_CHARGE, add(var(ASHVEIL_CHARGE), n(-1.))));
        }
        let hit = self.hit(ratio / 10., 0.5, AttackType::Insert, AbilityTarget);
        effects.extend(hit.clone());
        effects.extend([energy(energy_gain), repeat(9, hit)]);
        effects
    }

    pub(crate) fn modifiers(&self, reduction: f64) -> BTreeMap<String, ModifierDefinition> {
        let eid = self.input.eidolons;
        let mut modifiers = BTreeMap::new();
        modifiers.insert(ASHVEIL_BAIT.into(), status(vec![]));
        let mut defense = vec![bonus(Property::DefenseReductionTaken, reduction)];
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
        if let Some((base, per_layer)) = self.follow_bonus {
            modifiers.insert(
                FOLLOW_BONUS.into(),
                status(vec![PropertyChange {
                    property: Property::InsertDamageBonus,
                    value: add(n(base), times(var(ASHVEIL_GLUTTONY), per_layer)),
                }]),
            );
        }
        if let Some(crit) = self.insert_crit {
            modifiers.insert(TEAM.into(), status(vec![bonus(Property::CritDamage, 0.4)]));
            modifiers.insert(
                INSERT_CRIT.into(),
                status(vec![bonus(Property::InsertCritDamage, crit)]),
            );
        }
        modifiers
    }

    pub(crate) fn opening(&self) -> Vec<Effect> {
        let mut opening = vec![];
        if self.follow_bonus.is_some() {
            opening.push(apply(FOLLOW_BONUS, SelfUnit));
        }
        if self.insert_crit.is_some() {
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
        }
        opening
    }

    pub(crate) fn cleanup(&self) -> Vec<Effect> {
        let mut cleanup = vec![
            remove(ASHVEIL_BAIT, AllEnemies),
            remove(DEFENSE, AllEnemies),
        ];
        if self.insert_crit.is_some() {
            cleanup.extend([remove(TEAM, AllAllies), remove(INSERT_CRIT, AllAllies)]);
        }
        cleanup
    }

    pub(crate) fn trigger(
        &self,
        event: BattleEvent,
        subject: Option<&str>,
        effects: Vec<Effect>,
    ) -> Trigger {
        Trigger {
            owner: self.input.owner.clone(),
            event,
            subject: subject.map(str::to_owned),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects,
        }
    }

    pub(crate) fn memosprite_enter(&self) -> Trigger {
        self.trigger(
            BattleEvent::MemospriteEnter,
            None,
            vec![apply(INSERT_CRIT, Target::EventTarget)],
        )
    }

    // 按整次攻击命中的旧标记判定。每次命中饲饵的攻击回能，待执行的同名追击合并。
    pub(crate) fn on_attack(&self, hit_bait: Condition) -> Trigger {
        self.trigger(
            BattleEvent::AttackCompleted,
            None,
            vec![when(
                hit_bait,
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
        )
    }

    fn basic(&self, ratio: f64) -> Action {
        Action {
            sp_gain: 1,
            energy_gain: 20.,
            ..action(
                BASIC,
                ActionKind::Basic,
                self.hit(ratio, 10., AttackType::Direct, AbilityTarget),
            )
        }
    }

    fn insert(&self, talent: f64, ultimate: f64, enhanced: bool) -> Action {
        let mut effects = vec![];
        if self.input.traces.b1 {
            effects.push(apply(INSERT, SelfUnit));
        }
        effects.extend(self.follow_hits(talent, 5., !enhanced));
        if enhanced {
            effects.push(reset_spent());
            let mut consume = vec![record(USED, n(1.)), spend_four(), record_spent()];
            if self.follow_bonus.is_some() {
                consume.push(apply(FOLLOW_BONUS, SelfUnit));
            }
            consume.push(repeat(
                10,
                self.hit(ultimate / 20., 0., AttackType::Insert, ContextTarget),
            ));
            // 每轮锁定一名饲饵，死亡后下一轮才换目标。每轮最多击杀一人补一层。
            effects.push(repeat(
                (u32::from(self.cap) - 1) / 3,
                vec![
                    record(USED, n(0.)),
                    when(
                        can_spend(),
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
        if self.input.traces.b1 {
            effects.push(remove(INSERT, SelfUnit));
        }
        effects.extend(self.gain(2.));
        if enhanced && self.input.eidolons >= 2 {
            effects.push(self.refund());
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
    let basic = 0.4 + 0.1 * f64::from(input.levels.basic + e3);
    let skill = growth(input.levels.skill + e5);
    let ultimate = 2. * growth(input.levels.ultimate + 2 * e3);
    let talent = growth(input.levels.talent + e5);
    let r = Rules {
        input,
        cap: if eid >= 2 { 18 } else { 12 },
        gain_on_cast: input.traces.b1,
        follow_bonus: input.traces.b2.then_some((0.8, 0.1)),
        insert_crit: input.traces.b3.then_some(0.8),
    };
    let m = &mut scene.mechanics;
    let unit = &mut scene.allies[index];
    let owner = &input.owner;
    let mut modifiers = r.modifiers(skill * 0.2);
    if input.traces.b1 {
        modifiers.insert(INSERT.into(), status(vec![]));
    }

    let mut opening = r.opening();
    opening.extend(mark());
    let revive = opening.clone();
    if input.technique {
        opening.extend(r.hit(1., 0., AttackType::Maze, AllEnemies));
    }
    let mut defeated = mark();
    if input.traces.b1 {
        defeated.push(when(has(INSERT, SelfUnit), r.gain(1.)));
    }
    let mut triggers = vec![
        r.trigger(BattleEvent::BattleStart, None, opening),
        r.trigger(BattleEvent::WaveStart, None, mark()),
        r.trigger(BattleEvent::EnemyReinforced, None, mark()),
        r.trigger(BattleEvent::EnemyPhaseChanged, None, mark()),
        r.trigger(BattleEvent::EnemyDefeated, None, defeated),
        r.on_attack(Condition::TeammateAttackHitModifier {
            id: ASHVEIL_BAIT.into(),
        }),
        r.trigger(BattleEvent::Death, Some(owner), r.cleanup()),
        r.trigger(BattleEvent::Revive, Some(owner), revive),
    ];
    if r.insert_crit.is_some() {
        triggers.push(r.memosprite_enter());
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
        r.basic(basic),
        r.skill(skill, skill * 0.5, 1),
        Action {
            energy_gain: 5.,
            ..r.ultimate(
                transfer().into(),
                unit.max_energy,
                ultimate,
                1.5,
                AbilityTarget,
            )
        },
        r.insert(talent, ultimate, false),
        r.insert(talent, ultimate, true),
    ];
    Ok(())
}
