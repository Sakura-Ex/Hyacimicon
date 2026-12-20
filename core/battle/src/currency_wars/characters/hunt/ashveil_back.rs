//! 4.7 S2 后台 150402。dfdfe3337 GridFightBackBESkillConfig、GridFightRoleStar、
//! GridFightBackRoleRank 和 GridFightRankSkillModify。行号对应
//! BattleEvent_GridFight_S2_Ashveil_00_Ability.json，动态参数由同名 Config 绑定。
use crate::{
    dynamic_scope::DynamicScope,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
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
const PASSIVE: &str = "ashveil.passive";

pub(crate) struct Kit {
    pub front: f64,
    pub back: f64,
    pub variables: BTreeMap<String, f64>,
    pub modifiers: BTreeMap<String, ModifierDefinition>,
    pub priorities: BTreeMap<String, String>,
    pub actions: Vec<Action>,
    pub triggers: Vec<Trigger>,
}

struct Rates {
    main: f64,
    extra: f64,
    feast: f64,
    cap: u8,
    eid: u8,
    break_damage: Option<BreakDamage>,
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

// 9716–9789。饲饵仍在时保留原目标。补位敌人也立即受到全场减防。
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

    // 9218–9246 只限制现有层数。六魂按每次获得量独立叠加，消耗时保留。
    fn gain(&self, amount: Expr) -> Vec<Effect> {
        let mut effects = vec![
            set(
                ASHVEIL_GLUTTONY,
                Expr::Minimum {
                    left: Box::new(add(var(ASHVEIL_GLUTTONY), amount.clone())),
                    right: Box::new(n(f64::from(self.cap))),
                },
            ),
            apply(FOLLOW_BONUS, SelfUnit),
        ];
        if self.eid >= 6 {
            effects.push(Effect::AddModifier {
                id: EARNED.into(),
                target: SelfUnit,
                stacks: amount,
            });
        }
        effects
    }

    fn skill(&self) -> Action {
        // 463–519 先检查旧标记，再转移并获得一层。618 第一段后恢复能量。
        let flag = |value| Effect::SetScopedDynamicValue {
            scope: DynamicScope::Ability,
            key: "was_bait".into(),
            value: n(value),
        };
        let mut hits = vec![Effect::Conditional {
            condition: has(ASHVEIL_BAIT, AbilityTarget),
            then_effects: vec![flag(1.)],
            else_effects: vec![
                flag(0.),
                remove(ASHVEIL_BAIT, AllEnemies),
                apply(ASHVEIL_BAIT, AbilityTarget),
            ],
        }];
        hits.extend(self.gain(n(1.)));
        hits.extend(self.hit(self.main * 0.6, 12., AttackType::Direct, AbilityTarget));
        hits.push(energy(30.));
        hits.extend(self.hit(self.main * 0.4, 8., AttackType::Direct, AbilityTarget));
        let was_bait = Expr::ScopedVariable {
            scope: DynamicScope::Ability,
            key: "was_bait".into(),
        };
        hits.push(when(
            enough(was_bait, 1.),
            self.hit(self.extra, 0., AttackType::Direct, AbilityTarget),
        ));
        action(
            ASHVEIL_SKILL,
            ActionKind::Skill,
            vec![Effect::WithDynamicScope {
                scope: DynamicScope::Ability,
                effects: hits,
            }],
        )
    }

    fn ultimate(&self, cost: f64) -> Action {
        // 7667–7971。十五段和五段每段各占 5%，结束后登记强化追击并补满充能。
        let mut effects = self.gain(n(2.));
        if self.eid >= 4 {
            effects.push(apply(ATTACK, SelfUnit));
        }
        effects.push(repeat(
            20,
            self.hit(self.main / 20., 1., AttackType::Ultimate, AllEnemies),
        ));
        effects.push(when(
            bait_present(),
            vec![follow(ASHVEIL_ENHANCED_FOLLOW_UP)],
        ));
        effects.push(set(ASHVEIL_CHARGE, n(3.)));
        // 终结技没有 ModifySPNew。回能来自后续强化追击，且仅一次。
        Action {
            energy_cost: cost,
            ..action(ASHVEIL_ULTIMATE, ActionKind::Ultimate, effects)
        }
    }

    fn normal(&self) -> Action {
        // 1836、2145–2269。在出手时花费，首段后只回一次能量，攻击收尾后叠层。
        let hit = self.hit(self.main / 10., 0.5, AttackType::Insert, AbilityTarget);
        let mut effects = vec![set(ASHVEIL_CHARGE, add(var(ASHVEIL_CHARGE), n(-1.)))];
        effects.extend(hit.clone());
        effects.extend([energy(10.), repeat(9, hit), Effect::AttackFinish]);
        effects.extend(self.gain(n(2.)));
        action(ASHVEIL_FOLLOW_UP, ActionKind::FollowUp, effects)
    }

    fn enhanced(&self, enemies: u32) -> Action {
        // 2995、5157–5544。首击三段，尾击另算一次完整天赋伤害。
        let mut effects = Vec::new();
        for fraction in [0.334, 0.333, 0.333] {
            effects.extend(self.hit(
                self.main * fraction,
                5. * fraction,
                AttackType::Insert,
                AllEnemies,
            ));
        }
        effects.push(energy(10.));
        let spent = || Expr::ScopedVariable {
            scope: DynamicScope::Ability,
            key: SPENT.into(),
        };
        let record = |value| Effect::SetScopedDynamicValue {
            scope: DynamicScope::Ability,
            key: SPENT.into(),
            value,
        };
        let mut consume = vec![
            set(ASHVEIL_GLUTTONY, add(var(ASHVEIL_GLUTTONY), n(-4.))),
            apply(FOLLOW_BONUS, SelfUnit),
        ];
        if self.eid >= 2 {
            effects.push(record(n(0.)));
            consume.push(record(add(spent(), n(4.))));
        }
        // 4150–4254。每次先扣四层，再打两个半段。每名敌人消灭时最多再提供两层，
        // 因而可由本波人数给出循环上界。每轮重读层数，场上全灭立即跳过余下伤害。
        consume.push(repeat(
            2,
            self.hit(self.feast / 2., 0., AttackType::Insert, AllEnemies),
        ));
        let can_eat = Condition::All {
            conditions: vec![
                Condition::HasSelectableEnemy,
                enough(var(ASHVEIL_GLUTTONY), 4.),
            ],
        };
        effects.push(repeat(
            u32::from(self.cap) / 4 + enemies / 2,
            vec![when(can_eat, consume)],
        ));
        effects.push(when(
            Condition::HasSelectableEnemy,
            self.hit(self.main, 5., AttackType::Insert, AllEnemies),
        ));
        effects.push(Effect::AttackFinish);
        effects.extend(self.gain(n(2.)));
        // 4753–4884。只对本次实际消耗总数取整一次，返还量也计入六魂。
        if self.eid >= 2 {
            let refund = Expr::Floor {
                value: Box::new(times(spent(), 0.35)),
            };
            effects.push(when(enough(spent(), 4.), self.gain(refund)));
            effects = vec![Effect::WithDynamicScope {
                scope: DynamicScope::Ability,
                effects,
            }];
        }
        action(ASHVEIL_ENHANCED_FOLLOW_UP, ActionKind::FollowUp, effects)
    }
}

pub(crate) fn back(
    input: &CharacterBuild,
    attack: f64,
    energy_cost: f64,
    enemies: u32,
) -> Result<Kit, String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Ashveil requires 1 to 3 stars".into()),
    };
    let eid = input.eidolons;
    let r = Rates {
        main: [3., 3.75, 30.][i],
        extra: [2., 2.5, 20.][i],
        feast: [2., 2.5, 3.6][i],
        cap: if eid >= 2 { 24 } else { 16 },
        eid,
        break_damage: input.break_damage,
    };
    let boost = [0.8, 1., 1.2][i];
    let mut modifiers = BTreeMap::new();
    let mut passive = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: times(
            Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            },
            [0.6, 1., 1.4][i],
        ),
    }];
    // 15040203、15040205 与后台翡翠一致，按独立星魂来源分别结算。
    for rank in [3, 5] {
        if eid >= rank {
            passive.push(bonus(
                Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                0.08,
            ));
        }
    }
    modifiers.insert(PASSIVE.into(), status(passive));
    modifiers.insert(ASHVEIL_BAIT.into(), status(vec![]));
    let mut defense = vec![bonus(Property::DefenseReductionTaken, [0.3, 0.4, 0.5][i])];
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
        // 7733–7772。与后台翡翠相同，按组装方提供的入场攻击计算。
        modifiers.insert(
            ATTACK.into(),
            ModifierDefinition {
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                ..status(vec![bonus(
                    Property::Bonus(Attribute::Attack),
                    attack * 0.4,
                )])
            },
        );
    }
    // 899–945、8128–8260。普通暴伤由衣匠继承，追击暴伤按伤害类型额外结算。
    modifiers.insert(TEAM.into(), status(vec![bonus(Property::CritDamage, 0.4)]));
    modifiers.insert(
        INSERT_CRIT.into(),
        status(vec![bonus(Property::InsertCritDamage, boost)]),
    );
    modifiers.insert(
        FOLLOW_BONUS.into(),
        status(vec![PropertyChange {
            property: Property::InsertDamageBonus,
            value: add(
                n(boost),
                times(var(ASHVEIL_GLUTTONY), [0.1, 0.125, 0.15][i]),
            ),
        }]),
    );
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
    let mut opening = vec![
        apply(PASSIVE, SelfUnit),
        apply(FOLLOW_BONUS, SelfUnit),
        apply(INSERT_CRIT, AllAllies),
    ];
    for row in [BattleRow::Front, BattleRow::Back] {
        opening.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::RosterRow(row),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(TEAM, ContextTarget)],
        });
    }
    // 961–1128。退场与转阶段都增加两层婪酣并结算六魂。转阶段清除状态时补回饲饵与减防。
    let mut enemy_transition = r.gain(n(2.));
    enemy_transition.extend(mark());
    // 796–890。只看前台本次攻击命中的旧标记。无充能仍固定回能。
    let on_attack = when(
        Condition::FrontAttackHitModifier {
            id: ASHVEIL_BAIT.into(),
        },
        vec![
            Effect::Energy {
                amount: 8.,
                target: SelfUnit,
            },
            when(
                Condition::All {
                    conditions: vec![enough(var(ASHVEIL_CHARGE), 1.), bait_present()],
                },
                vec![follow(ASHVEIL_FOLLOW_UP)],
            ),
        ],
    );
    let mut revive = opening.clone();
    revive.extend(mark());
    let triggers = vec![
        trigger(BattleEvent::BattleStart, None, opening),
        trigger(BattleEvent::WaveStart, None, mark()),
        trigger(BattleEvent::EnemyReinforced, None, mark()),
        trigger(BattleEvent::EnemyDefeated, None, enemy_transition.clone()),
        trigger(BattleEvent::EnemyPhaseChanged, None, enemy_transition),
        trigger(BattleEvent::AfterAttack, None, vec![on_attack]),
        trigger(
            BattleEvent::MemospriteEnter,
            None,
            vec![apply(INSERT_CRIT, Target::EventTarget)],
        ),
        trigger(
            BattleEvent::Death,
            Some(&input.owner),
            vec![
                remove(ASHVEIL_BAIT, AllEnemies),
                remove(DEFENSE, AllEnemies),
                remove(TEAM, AllAllies),
                remove(INSERT_CRIT, AllAllies),
            ],
        ),
        trigger(BattleEvent::Revive, Some(&input.owner), revive),
    ];
    Ok(Kit {
        front: [100., 160., 220.][i],
        back: [200., 320., 2000.][i],
        // 1148–1176 直接读取 SkillP01 前两项，覆盖后台面板显示的 3/5。
        variables: BTreeMap::from([(ASHVEIL_CHARGE.into(), 2.), (ASHVEIL_GLUTTONY.into(), 0.)]),
        modifiers,
        priorities: [ASHVEIL_SKILL, ASHVEIL_FOLLOW_UP]
            .into_iter()
            .map(|id| (id.into(), ASHVEIL_BAIT.into()))
            .collect(),
        actions: vec![
            r.skill(),
            r.ultimate(energy_cost),
            r.normal(),
            r.enhanced(enemies),
        ],
        triggers,
    })
}
