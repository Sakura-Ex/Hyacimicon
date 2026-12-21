//! 强化卡芙卡。4.7 TurnBasedGameData dfdfe3337。
//! AvatarEnhancedSkill、AvatarSkillConfig 1100501–04/07、
//! AvatarRankConfig 1100501–06、AvatarSkillTreeConfig 11005101–03。
//! 行号对应 Avatar_Advanced_Kafka_00_Ability.json。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

pub(crate) struct Kit {
    pub actions: Vec<Action>,
    pub triggers: Vec<Trigger>,
    pub modifiers: BTreeMap<String, ModifierDefinition>,
    pub statuses: BTreeMap<String, StatusRule>,
}

#[derive(Clone, Copy)]
pub(crate) struct Talent {
    pub base: f64,
    pub growth: f64,
    pub before_shock: &'static [f64],
    pub after_shock: f64,
    pub group: bool,
}

const BASE_TALENT: Talent = Talent {
    base: 0.42,
    growth: 0.098,
    before_shock: &[0.15, 0.15, 0.15, 0.15, 0.15, 0.25],
    after_shock: 0.,
    group: false,
};

struct Rates {
    basic: f64,
    skill: f64,
    splash: f64,
    detonate: f64,
    adjacent_detonate: f64,
    ultimate: f64,
    ultimate_detonate: f64,
    shock: f64,
    follow: f64,
    talent: Talent,
    eidolons: u8,
    traces: Traces,
    break_damage: Option<BreakDamage>,
}

// 1–6 级每级一个成长单位，7–10 级每级 1.25，11–12 级每级一个。
fn growth(level: u8) -> f64 {
    let levels = level - 1;
    f64::from(levels) + 0.25 * f64::from(levels.saturating_sub(5).min(4))
}

// 终结技触电与直伤的成长曲线不同。以一级触电倍率的 3/32 为成长单位。
fn shock_ratio(level: u8) -> f64 {
    let steps = match level {
        1..=5 => f64::from(level - 1),
        6 => 5.5,
        7 => 7.5,
        8 => 10.,
        9 => 13.,
        10 => 16.,
        _ => 16. + 1.3 * f64::from(level - 10),
    };
    1.16 * (1. + 3. / 32. * steps)
}

impl Rates {
    fn new(input: &CharacterBuild, talent: Talent) -> Self {
        let eidolons = input.eidolons;
        let levels = input.levels;
        let basic_level = levels.basic + u8::from(eidolons >= 3);
        let skill = growth(levels.skill + 2 * u8::from(eidolons >= 3));
        let ultimate_level = levels.ultimate + 2 * u8::from(eidolons >= 5);
        let ultimate = growth(ultimate_level);
        let follow = growth(levels.talent + 2 * u8::from(eidolons >= 5));
        Self {
            basic: 0.5 + 0.1 * f64::from(basic_level - 1),
            skill: 0.8 + 0.08 * skill,
            splash: 0.3 + 0.03 * skill,
            detonate: 0.6 + 0.015 * skill,
            adjacent_detonate: 0.4 + 0.01 * skill,
            ultimate: 0.48 + 0.032 * ultimate,
            ultimate_detonate: 1. + 0.02 * ultimate,
            shock: shock_ratio(ultimate_level) + if eidolons >= 6 { 1.56 } else { 0. },
            follow: talent.base + talent.growth * follow,
            talent,
            eidolons,
            traces: input.traces,
            break_damage: input.break_damage,
        }
    }

    fn hit(&self, target: Target, attack_type: AttackType, ratio: f64, stance: f64) -> Vec<Effect> {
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

    fn vulnerability(&self, target: Target) -> Vec<Effect> {
        if self.eidolons >= 1 {
            vec![apply(KAFKA_DOT_VULNERABILITY, target)]
        } else {
            Vec::new()
        }
    }

    fn basic(&self) -> Action {
        let mut effects = self.vulnerability(AbilityTarget);
        for _ in 0..2 {
            effects.extend(self.hit(AbilityTarget, AttackType::Direct, self.basic * 0.5, 5.));
        }
        Action {
            sp_gain: 1,
            energy_gain: 20.,
            ..action(KAFKA_BASIC, ActionKind::Basic, effects)
        }
    }

    fn skill(&self) -> Action {
        // 529–574、594–812、910–975。主目标与相邻目标分别使用自己的引爆倍率。
        let mut effects = Vec::new();
        if self.eidolons >= 1 {
            effects.push(area(TargetArea::Blast, self.vulnerability(ContextTarget)));
        }
        for fraction in [0.2, 0.3, 0.5] {
            effects.extend(self.hit(
                AbilityTarget,
                AttackType::Direct,
                self.skill * fraction,
                20. * fraction,
            ));
        }
        effects.push(area(
            TargetArea::Splash,
            self.hit(ContextTarget, AttackType::Direct, self.splash, 10.),
        ));
        effects.push(detonate(AbilityTarget, self.detonate));
        effects.push(area(
            TargetArea::Splash,
            vec![detonate(ContextTarget, self.adjacent_detonate)],
        ));
        Action {
            sp_cost: 1,
            energy_gain: 30.,
            ..action(KAFKA_SKILL, ActionKind::Skill, effects)
        }
    }

    fn ultimate(&self) -> Action {
        // 1333–1669。直伤后施加触电，随后引爆全部持续伤害，三行迹再恢复充能。
        let mut effects = self.vulnerability(AllEnemies);
        effects.extend(self.hit(AllEnemies, AttackType::Ultimate, self.ultimate, 20.));
        effects.push(apply(KAFKA_SHOCK, AllEnemies));
        effects.push(detonate(AllEnemies, self.ultimate_detonate));
        if self.traces.b3 {
            effects.push(change_charge(1.));
        }
        Action {
            energy_cost: 120.,
            energy_gain: 5.,
            ..action(KAFKA_ULTIMATE, ActionKind::Ultimate, effects)
        }
    }

    fn follow_up(&self) -> Action {
        // 2774–2810、3053–3535。实际出手时扣一次，基础追击六段后施加触电。
        let target = if self.talent.group {
            AllEnemies
        } else {
            AbilityTarget
        };
        let mut effects = vec![change_charge(-1.)];
        effects.extend(self.vulnerability(target));
        for &fraction in self.talent.before_shock {
            effects.extend(self.hit(
                target,
                AttackType::Insert,
                self.follow * fraction,
                10. * fraction,
            ));
        }
        effects.push(apply(KAFKA_SHOCK, target));
        if self.traces.b3 {
            effects.push(detonate(target, 0.8));
        }
        if self.talent.after_shock > 0. {
            let fraction = self.talent.after_shock;
            effects.extend(self.hit(
                target,
                AttackType::Insert,
                self.follow * fraction,
                10. * fraction,
            ));
        }
        Action {
            energy_gain: 10.,
            ..action(KAFKA_FOLLOW_UP, ActionKind::FollowUp, effects)
        }
    }

    fn technique(&self) -> Vec<Effect> {
        // 4052–4250。秘技与终结技共用触电倍率、六魂延长与同来源刷新规则。
        let mut effects = self.vulnerability(AllEnemies);
        effects.extend(self.hit(AllEnemies, AttackType::Maze, 0.5, 20.));
        effects.push(Effect::AttackFinish);
        effects.push(apply(KAFKA_SHOCK, AllEnemies));
        effects
    }
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn charge() -> Expr {
    Expr::Variable {
        key: KAFKA_CHARGE.into(),
    }
}

fn change_charge(delta: f64) -> Effect {
    let next = Expr::Add {
        left: Box::new(charge()),
        right: Box::new(n(delta)),
    };
    Effect::SetDynamicValue {
        key: KAFKA_CHARGE.into(),
        value: Expr::Minimum {
            left: Box::new(n(2.)),
            right: Box::new(Expr::Maximum {
                left: Box::new(n(0.)),
                right: Box::new(next),
            }),
        },
        target: SelfUnit,
    }
}

fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        effects,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
    }
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn detonate(target: Target, ratio: f64) -> Effect {
    Effect::Detonate {
        ratio,
        element: None,
        target,
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn status(properties: Vec<PropertyChange>, lifetime: Option<Lifetime>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        lifetime,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        burn_ratio: None,
    }
}

fn owner_ticks(event: BattleEvent, ticks: u32) -> Option<Lifetime> {
    Some(Lifetime {
        event,
        unit: TickUnit::Owner,
        ticks,
    })
}

pub(crate) fn build(input: &CharacterBuild, replacement: Option<Talent>) -> Kit {
    let r = Rates::new(input, replacement.unwrap_or(BASE_TALENT));
    let mut modifiers = BTreeMap::new();
    let mut statuses = BTreeMap::new();
    let debuff = StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: Some(Chance::Base(1.)),
    };
    modifiers.insert(
        KAFKA_SHOCK.into(),
        status(
            vec![change(Property::Dot(Element::Thunder), r.shock)],
            owner_ticks(
                BattleEvent::NormalTurnStartEnd,
                2 + u32::from(r.eidolons >= 6),
            ),
        ),
    );
    statuses.insert(KAFKA_SHOCK.into(), debuff);
    if r.eidolons >= 1 {
        modifiers.insert(
            KAFKA_DOT_VULNERABILITY.into(),
            status(
                vec![change(Property::DotVulnerability, 0.3)],
                owner_ticks(BattleEvent::TurnEnd, 2),
            ),
        );
        statuses.insert(KAFKA_DOT_VULNERABILITY.into(), debuff);
    }

    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: input.owner.clone(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    let owner = Some(input.owner.as_str());
    let mut triggers = Vec::new();
    let mut opening = Vec::new();
    let mut team = Vec::new();
    // 强化行迹 11005101 持续监听效果命中变化，强化二魂使用 33%。
    if r.traces.b1 {
        team.push(change(
            Property::AttackBonusIfEffectHit {
                threshold_percent: 75,
            },
            1.,
        ));
    }
    if r.eidolons >= 2 {
        team.push(change(Property::DotDamageBonus, 0.33));
    }
    if !team.is_empty() {
        let lifetime = Lifetime {
            event: BattleEvent::Death,
            unit: TickUnit::Source,
            ticks: 1,
        };
        modifiers.insert(KAFKA_TEAM.into(), status(team, Some(lifetime)));
        // 前台包含忆灵。复活和入场时只给缺少增益的单位补发。
        let grant = Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Row(BattleRow::Front),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![when(
                Condition::Not {
                    condition: Box::new(Condition::HasModifier {
                        id: KAFKA_TEAM.into(),
                        target: ContextTarget,
                    }),
                },
                vec![apply(KAFKA_TEAM, ContextTarget)],
            )],
        };
        opening.push(grant.clone());
        triggers.push(trigger(
            BattleEvent::MemospriteEnter,
            None,
            vec![grant.clone()],
        ));
        triggers.push(trigger(BattleEvent::Revive, None, vec![grant]));
    }
    if input.technique {
        opening.extend(r.technique());
    }
    if !opening.is_empty() {
        triggers.push(trigger(BattleEvent::BattleStart, None, opening));
    }

    // 两种天赋的 AbilityOwnerInsertCount 均为 1。普通形态继承主目标，玩法形态使用群攻。
    let request = Effect::RequestUniqueFollowUp {
        action: KAFKA_FOLLOW_UP.into(),
        inherit_primary: !r.talent.group,
    };
    triggers.push(trigger(
        BattleEvent::AttackCompleted,
        None,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::AllyAttackHitEnemy,
                    Condition::Compare {
                        left: charge(),
                        comparison: Comparison::GreaterEqual,
                        right: n(1.),
                    },
                ],
            },
            vec![request],
        )],
    ));
    triggers.push(trigger(
        BattleEvent::TurnEnd,
        owner,
        vec![change_charge(1.)],
    ));
    // 3585–3658。本人或队友击杀带任意来源触电的敌人时回能。
    if r.traces.b2 {
        triggers.push(trigger(
            BattleEvent::Kill,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventTargetHasDot {
                            element: Element::Thunder,
                        },
                        Condition::Any {
                            conditions: vec![
                                Condition::EventSourceIsTeammate,
                                Condition::EventFlag {
                                    flag: EventFlag::SourceIsSelf,
                                },
                            ],
                        },
                    ],
                },
                vec![energy(5.)],
            )],
        ));
    }
    // 4436–4508。监听本人造成的雷属性持续伤害，包含引爆和击破触电。
    if r.eidolons >= 4 {
        triggers.push(trigger(
            BattleEvent::DamageResolved,
            owner,
            vec![when(
                Condition::DotElement {
                    element: Element::Thunder,
                },
                vec![energy(2.)],
            )],
        ));
    }
    Kit {
        actions: vec![r.skill(), r.basic(), r.ultimate(), r.follow_up()],
        triggers,
        modifiers,
        statuses,
    }
}
