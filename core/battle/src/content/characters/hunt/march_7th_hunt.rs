//! 巡猎三月七的拜师、充能与连击。师父按本场友方实例绑定，命途决定附加伤害或削韧加成。

mod generated_ai;
use crate::{
    content::{
        characters::{
            attack_damage, n, skill_growth_steps,
            support::{change, grant, has, revoke, when},
        },
        prelude::*,
    },
    elements::{
        DamageElement,
        Element::{self, Imaginary},
    },
    expression::Expression as E,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
pub(crate) use generated_ai::back_score;
use Target::{AbilityTarget, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("march_7th_hunt.basic");
const SKILL: ActionKey = ActionKey::new("march_7th_hunt.skill");
const ULT: ActionKey = ActionKey::new("march_7th_hunt.ultimate");
const FOLLOW: ActionKey = ActionKey::new("march_7th_hunt.follow_up");
const ENHANCED: ActionKey = ActionKey::new("march_7th_hunt.enhanced");
const CHARGE: VariableKey = VariableKey::new(0, "march_7th_hunt.charge");
const HITS: VariableKey = VariableKey::new(1, "march_7th_hunt.hits");
const READY: VariableKey = VariableKey::new(2, "march_7th_hunt.follow_ready");
const CHARGED: VariableKey = VariableKey::new(3, "march_7th_hunt.charged");
pub(crate) const MASTER: ModifierKey = ModifierKey::new("march_7th_hunt.master");
pub(crate) const STUDENT: ModifierKey = ModifierKey::new("march_7th_hunt.student");
const BOOST: ModifierKey = ModifierKey::new("march_7th_hunt.boost");
const UPGRADE: ModifierKey = ModifierKey::new("march_7th_hunt.upgrade");
const CRIT: ModifierKey = ModifierKey::new("march_7th_hunt.critical");
const LESSON: ModifierKey = ModifierKey::new("march_7th_hunt.lesson");

/// 按施加者区分状态。强化普攻给师父的增益按师父回合计时。
pub(crate) fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: (key == LESSON).then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
                properties,
            },
            None,
        )
        .map_err(|id| format!("conflicting March 7th modifier {id}"))
}

fn action(key: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: key.into(),
        kind,
        sp_cost: u8::from(key == SKILL),
        sp_gain: u8::from(key == BASIC),
        energy_cost: if key == ULT { 110. } else { 0. },
        energy_gain,
        effects,
    }
}

fn plus(key: VariableKey, amount: f64) -> E {
    E::Add {
        left: key.read().into(),
        right: n(amount).into(),
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn kind(kind: ActionKind) -> Condition {
    Condition::ActionKind { kind }
}

fn equals(key: VariableKey, value: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
        comparison: Comparison::Equal,
        right: n(value),
    }
}

/// 充能至多保留十点。首次达到七点时执行调用方提供的行动提前效果。
fn charge(advance: Effect) -> Vec<Effect> {
    vec![
        CHARGE.set(E::Minimum {
            left: n(10.).into(),
            right: plus(CHARGE, 1.).into(),
        }),
        when(
            Condition::All {
                conditions: vec![
                    Condition::Compare {
                        left: CHARGE.read(),
                        comparison: Comparison::GreaterEqual,
                        right: n(7.),
                    },
                    not(has(BOOST, SelfUnit)),
                ],
            },
            vec![grant(BOOST, SelfUnit), advance],
        ),
    ]
}

fn master(target: Target) -> Condition {
    Condition::OwnerHasModifier {
        id: MASTER.into(),
        target,
    }
}

/// 移除上一次拜师关系，为指定友方和三月七登记本次关系。
pub(crate) fn bind(target: Target) -> Vec<Effect> {
    vec![
        revoke(MASTER),
        revoke(STUDENT),
        grant(MASTER, target),
        when(master(target), vec![grant(STUDENT, SelfUnit)]),
    ]
}

fn on_master(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RosterRowIncludingUnselectable(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![when(master(ContextTarget), effects)],
    }
}

fn offensive(path: CharacterPath) -> bool {
    matches!(
        path,
        CharacterPath::Hunt
            | CharacterPath::Destruction
            | CharacterPath::Erudition
            | CharacterPath::Remembrance
            | CharacterPath::Elation
    )
}

/// 按本场阵容和站位生成攻击段、追加攻击和师父响应。
pub(crate) struct Kit<'a> {
    pub(crate) build: &'a CharacterBuild,
    pub(crate) team: &'a Team,
    pub(crate) fixed_masters: Vec<UnitId>,
    pub(crate) back: bool,
    pub(crate) additional: f64,
    pub(crate) enhanced: f64,
}

impl Kit<'_> {
    pub(crate) fn fixed_masters(scene: &CharacterSetup<'_>, team: &Team) -> Vec<UnitId> {
        scene
            .participants()
            .filter(|(i, unit)| {
                scene.ally_row(*i) == BattleRow::Front && !team.elements.contains_key(&unit.id)
            })
            .map(|(_, unit)| unit.id)
            .collect()
    }

    /// 按师父属性判定额外弱点，击破属性始终为虚数。普通攻击的附加伤害只在末段结算。
    fn segment(&self, ty: AttackType, ratio: f64, stance: f64, last: bool) -> Effect {
        let mut effects = vec![attack_damage(Imaginary, AbilityTarget, ty, n(ratio))];
        let toughness = |profile, amount, ignore_weakness| Effect::ElementalToughness {
            amount,
            element: Imaginary,
            ignore_weakness,
            efficiency: 0.,
            super_break: None,
            break_damage: profile,
            target: AbilityTarget,
        };
        let for_master = |id, extra| Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllyIncludingUnselectable(id),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![when(master(ContextTarget), extra)],
        };
        if let Some(profile) = self.build.break_damage {
            effects.push(when(
                not(has(STUDENT, SelfUnit)),
                vec![toughness(profile, stance, 0.)],
            ));
            for &id in &self.fixed_masters {
                effects.push(for_master(id, vec![toughness(profile, stance, 0.)]));
            }
        }
        for (&id, &element) in &self.team.elements {
            if id == self.build.owner {
                continue;
            }
            let attack = self.team.paths.get(&id).copied().is_some_and(offensive);
            let mut extra = Vec::new();
            if let Some(profile) = self.build.break_damage {
                let double = ty != AttackType::Ultimate && (self.back || !attack);
                let amount = if double { stance * 2. } else { stance };
                let normal = toughness(profile, amount, 0.);
                extra.push(
                    if (self.back || self.build.traces.b2) && element != Imaginary {
                        Effect::Conditional {
                            condition: Condition::AbilityTargetHasWeakness { element },
                            then_effects: vec![toughness(profile, amount, 1.)],
                            else_effects: vec![normal],
                        }
                    } else {
                        normal
                    },
                );
            }
            if last && ty != AttackType::Ultimate && (attack || self.back) {
                extra.push(additional(element, self.additional));
            }
            if !extra.is_empty() {
                effects.push(for_master(id, extra));
            }
        }
        Effect::AttackSegment { effects }
    }

    fn split(&self, follow: bool, ratio: f64) -> Action {
        let (key, kind, ty, stance, energy) = if follow {
            (FOLLOW, ActionKind::FollowUp, AttackType::Insert, 5., 5.)
        } else {
            (BASIC, ActionKind::Basic, AttackType::Direct, 10., 20.)
        };
        let mut effects = vec![
            self.segment(ty, ratio * 0.4, stance * 0.4, false),
            self.segment(ty, ratio * 0.6, stance * 0.6, true),
            Effect::AttackFinish,
        ];
        if !self.back {
            let advance = if follow {
                Effect::ActImmediately
            } else {
                Effect::Conditional {
                    condition: Condition::ExtraTurn,
                    then_effects: vec![Effect::ActImmediately],
                    else_effects: vec![Effect::AdvanceNext {
                        fraction: 1.,
                        target: SelfUnit,
                    }],
                }
            };
            effects.extend(charge(advance));
        }
        action(key, kind, if self.back { 0. } else { energy }, effects)
    }

    /// 先抽取连续命中的总段数。头三段固定，终结技强化与随机追加段共用同一主目标。
    fn enhanced(&self) -> Action {
        let mut effects = if self.back {
            rolls(3., 0.6)
        } else {
            vec![Effect::Conditional {
                condition: has(UPGRADE, SelfUnit),
                then_effects: rolls(5., 0.8),
                else_effects: rolls(3., 0.6),
            }]
        };
        if !self.back && self.build.eidolons >= 6 {
            effects.push(when(has(UPGRADE, SelfUnit), vec![grant(CRIT, SelfUnit)]));
        }
        let segment = self.segment(AttackType::Direct, self.enhanced, 5., true);
        effects.extend([segment.clone(), segment.clone(), segment.clone()]);
        effects.push(Effect::Repeat {
            count: plus(HITS, -3.),
            effects: vec![segment],
        });
        effects.push(Effect::AttackFinish);
        if self.back || self.build.traces.b3 {
            effects.push(on_master(vec![grant(LESSON, ContextTarget)]));
        }
        if !self.back {
            effects.extend([
                CHARGE.set(plus(CHARGE, -7.)),
                revoke(BOOST),
                revoke(UPGRADE),
            ]);
            if self.build.eidolons >= 6 {
                effects.push(revoke(CRIT));
            }
        }
        action(
            ENHANCED,
            ActionKind::Basic,
            if self.back { 0. } else { 30. },
            effects,
        )
    }

    /// 登记师父退场时的解除规则、二魂追击与强化普攻。后台形态同时解除强度转化。
    pub(crate) fn common(&self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        let b = self.build;
        let release = vec![revoke(MASTER), revoke(STUDENT)];
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::Death,
            vec![when(
                Condition::Any {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        },
                        Condition::All {
                            conditions: vec![
                                Condition::EventTargetIsCharacter,
                                master(Target::EventTarget),
                            ],
                        },
                    ],
                },
                release,
            )],
        ));
        scene.prepare_element(Imaginary);
        for &element in self.team.elements.values() {
            scene.prepare_element(element);
        }
        scene.prepare_ally_speeds();
        scene.set_variable(CHARGE, 0.)?;
        scene.set_variable(HITS, 0.)?;
        scene.set_variable(READY, 1.)?;
        scene.set_variable(CHARGED, 0.)?;
        register(
            scene,
            LESSON,
            vec![
                change(Property::CritDamage, 0.6),
                change(Property::Bonus(Attribute::BreakEffect), 0.36),
            ],
        )?;
        register(
            scene,
            STUDENT,
            if !self.back && b.eidolons >= 1 {
                vec![change(Property::SpeedAddedRatio, 0.1)]
            } else {
                vec![]
            },
        )?;
        let mut attack = vec![];
        if !self.back {
            let mut gain = charge(Effect::ActImmediately);
            gain.push(CHARGED.set(n(1.)));
            attack.push(when(equals(CHARGED, 0.), gain));
            scene.add_trigger(Trigger::new(
                b.owner,
                BattleEvent::ActionStart,
                vec![when(master(Target::EventSource), vec![CHARGED.set(n(0.))])],
            ));
            scene.add_trigger(Trigger::new(
                b.owner,
                BattleEvent::ActionEnd,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            master(Target::EventSource),
                            kind(ActionKind::Ultimate),
                            equals(CHARGED, 0.),
                        ],
                    },
                    charge(Effect::ActImmediately),
                )],
            ));
        }
        if b.eidolons >= 2 {
            scene.add_action(self.split(true, if self.back { 1. } else { 0.6 }));
            scene.add_trigger(Trigger {
                subject: Some(b.owner.into()),
                ..Trigger::new(b.owner, BattleEvent::TurnStart, vec![READY.set(n(1.))])
            });
            attack.push(when(
                Condition::All {
                    conditions: vec![
                        Condition::Any {
                            conditions: vec![kind(ActionKind::Basic), kind(ActionKind::Skill)],
                        },
                        Condition::CanFollowUp,
                        equals(READY, 1.),
                    ],
                },
                vec![
                    READY.set(n(0.)),
                    Effect::RequestFollowUpOnAllyAttack {
                        action: FOLLOW.into(),
                    },
                ],
            ));
        }
        if !attack.is_empty() {
            scene.add_trigger(Trigger::new(
                b.owner,
                BattleEvent::AttackCompleted,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            Condition::AllyAttackHitEnemy,
                            master(Target::EventSource),
                        ],
                    },
                    attack,
                )],
            ));
        }
        scene.auto_precheck(&[], &[ENHANCED], !self.back);
        scene.prefer_common_attack(
            ENHANCED,
            Imaginary,
            generated_ai::ENHANCED_WEIGHTS,
            self.back,
        );
        scene.add_action(self.enhanced());
        Ok(())
    }
}

fn additional(element: Element, ratio: f64) -> Effect {
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element },
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: AbilityTarget,
        counts_as_hit: false,
    }
}

/// 按固定概率连续尝试追加命中，首次失败或追加三次后停止抽取。
fn rolls(base: f64, probability: f64) -> Vec<Effect> {
    let mut next = Vec::new();
    for _ in 0..3 {
        let mut effects = vec![HITS.set(plus(HITS, 1.))];
        effects.extend(next);
        next = vec![Effect::DynamicChance {
            probability: n(probability),
            effects,
        }];
    }
    let mut effects = vec![HITS.set(n(base))];
    effects.extend(next);
    effects
}

/// 为本体和前台形态登记手动拜师、行动提前、秘技和星魂。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let e3 = u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let skill = skill_growth_steps(b.levels.skill + 2 * e3);
    let basic = 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1);
    let ult = 1.44 + 0.096 * skill_growth_steps(b.levels.ultimate + 2 * e5);
    let talent = 0.4 + 0.04 * skill_growth_steps(b.levels.talent + 2 * e5);
    let kit = Kit {
        build: b,
        team,
        fixed_masters: Kit::fixed_masters(scene, team),
        back: false,
        additional: 0.1 + 0.01 * skill,
        enhanced: basic * 0.8,
    };
    scene.ensure_base_speed(102.);
    register(
        scene,
        MASTER,
        vec![change(Property::SpeedAddedRatio, 0.06 + 0.004 * skill)],
    )?;
    register(scene, BOOST, vec![change(Property::DamageBonus, talent)])?;
    register(scene, UPGRADE, vec![])?;
    if b.eidolons >= 6 {
        register(scene, CRIT, vec![change(Property::CritDamage, 0.5)])?;
    }
    generated_ai::install(scene, BASIC, SKILL, ULT, Imaginary);

    scene.register_blast(
        ULT,
        Imaginary,
        generated_ai::ULT_WEIGHTS,
        false,
        SingleAttackScoring::MidHealthRawStrong,
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.after_equipment(score_masters);
    scene.target_other_character(SKILL, true);
    scene.auto_skip_with_modifier(SKILL.name(), STUDENT.name());
    for key in [SKILL, BASIC, ENHANCED] {
        if !scene.require_action_modifier(key.name(), BOOST.name(), key == ENHANCED) {
            return Err(format!("duplicate March action requirement {key:?}"));
        }
    }
    scene.set_actions(vec![
        action(SKILL, ActionKind::Skill, 30., bind(AbilityTarget)),
        kit.split(false, basic),
        action(
            ULT,
            ActionKind::Ultimate,
            5.,
            vec![
                kit.segment(AttackType::Ultimate, ult, 30., false),
                Effect::AttackFinish,
                grant(UPGRADE, SelfUnit),
            ],
        ),
    ]);
    kit.common(scene)?;
    let count = team
        .technique_counts
        .iter()
        .filter(|&(&id, _)| id != b.owner)
        .fold(0u8, |sum, (_, uses)| sum.saturating_add(*uses))
        .min(3);
    let mut opening = vec![CHARGE.set(n(f64::from(count)))];
    if b.technique {
        opening.push(Effect::RegenerateEnergy {
            target: SelfUnit,
            amount: n(30.),
        });
    }
    if b.traces.b1 {
        opening.push(Effect::Advance {
            target: SelfUnit,
            fraction: 0.25,
        });
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if b.eidolons >= 4 {
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(
                b.owner,
                BattleEvent::TurnStart,
                vec![Effect::RegenerateEnergy {
                    target: SelfUnit,
                    amount: n(5.),
                }],
            )
        });
    }
    Ok(())
}

/// 按队友的速度、命途与队伍输出权重生成自动拜师偏好。
fn score_masters(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let weights = scene
        .participants()
        .filter(|(index, unit)| unit.id != b.owner && scene.ally_row(*index) == BattleRow::Front)
        .map(|(_, unit)| {
            let id = unit.id;
            let carry = team
                .input
                .scores
                .get(&id)
                .map(|s| s.damage_carry)
                .or_else(|| team.damage_carry.get(&id).copied().flatten())
                .unwrap_or_default();
            let path = team.paths.get(&id).copied();
            (
                id,
                generated_ai::master(
                    carry,
                    path == Some(CharacterPath::Elation),
                    path.is_some_and(offensive),
                ),
            )
        })
        .collect();
    scene.set_ally_preference(SKILL, weights, None);
    scene.ally_action_rule(SKILL).score_attribute = Some(crate::model::AllyScoreAttribute::Speed);
    Ok(())
}
