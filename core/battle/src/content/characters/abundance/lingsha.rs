//! 灵砂与浮元共用灵砂的攻击力和效果来源。浮元有独立行动轴，插入追击保留当前进度。

use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    elements::Element::Fire,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("lingsha.basic");
const SKILL: ActionKey = ActionKey::new("lingsha.skill");
const ULT: ActionKey = ActionKey::new("lingsha.ultimate");
const FUYUAN: ActionKey = ActionKey::new("lingsha.fuyuan");
const LEFT: VariableKey = VariableKey::new(0, "lingsha.remaining");
const COUNT: VariableKey = VariableKey::new(1, "lingsha.candidates");
const DRAW: VariableKey = VariableKey::new(2, "lingsha.draw");
const PASSIVE: ModifierKey = ModifierKey::new("lingsha.passive");
const DRUNK: ModifierKey = ModifierKey::new("lingsha.befog");
const DEF: ModifierKey = ModifierKey::new("lingsha.defense_down");
const BREAK: ModifierKey = ModifierKey::new("lingsha.break_effect");
const RES: ModifierKey = ModifierKey::new("lingsha.resistance_down");
const TRACE_CD: ModifierKey = ModifierKey::new("lingsha.trace_cooldown");
const WARS_CD: ModifierKey = ModifierKey::new("lingsha.emergency_cooldown");
const HOLD: ModifierKey = ModifierKey::new("lingsha.hold_skill");

#[derive(Clone, Copy)]
/// 治疗量的攻击力系数与固定值。
pub(crate) struct Healing(pub(crate) f64, pub(crate) f64);

impl Healing {
    /// 同时缩放治疗的两部分，治疗量加成由结算时的面板提供。
    pub(crate) fn scaled(self, factor: f64) -> Self {
        Self(self.0 * factor, self.1 * factor)
    }

    fn effect(self) -> Effect {
        Effect::Heal {
            scale: Scale::Attack,
            ratio: self.0,
            flat: self.1,
            target: ContextTarget,
        }
    }
}

/// 灵砂的技能倍率与浮元速度。玩法层可按站位与星级覆盖各项。
pub(crate) struct Rates {
    basic: f64,
    pub(crate) skill: f64,
    pub(crate) skill_heal: Healing,
    pub(crate) ult: f64,
    pub(crate) ult_heal: Healing,
    pub(crate) drunk: f64,
    pub(crate) talent: f64,
    pub(crate) talent_heal: Healing,
    pub(crate) speed: f64,
    pub(crate) wars: bool,
    pub(crate) back: bool,
    pub(crate) healing_bonus: f64,
}

fn healing(level: u8, base: f64, flat: f64) -> Healing {
    let i = usize::from(level - 1);
    let ratio = [
        0., 0.005, 0.010, 0.015, 0.020, 0.024, 0.028, 0.032, 0.036, 0.040, 0.044, 0.048, 0.052,
        0.056, 0.060,
    ][i];
    let factor = [
        1., 1.6, 2.05, 2.5, 2.8, 3.1, 3.325, 3.55, 3.775, 4., 4.225, 4.45, 4.675, 4.9, 5.125,
    ][i];
    Healing(base + ratio, flat * factor)
}

impl Rates {
    /// 按行迹等级和星魂加级计算本体参数。
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let skill = b.levels.skill + 2 * e5;
        let ult = b.levels.ultimate + 2 * e3;
        let talent = b.levels.talent + 2 * e3;
        Self {
            basic: 0.5 + 0.1 * f64::from(b.levels.basic + e5 - 1),
            skill: 0.4 + 0.04 * growth(skill),
            skill_heal: healing(skill, 0.1, 105.),
            ult: 0.9 + 0.06 * growth(ult),
            ult_heal: healing(ult, 0.08, 90.),
            drunk: 0.15 + 0.01 * growth(ult),
            talent: 0.375 + 0.0375 * growth(talent),
            talent_heal: healing(talent, 0.08, 90.),
            speed: 90.,
            wars: false,
            back: false,
            healing_bonus: 0.,
        }
    }

    fn allies(&self, effects: Vec<Effect>) -> Effect {
        Effect::WithTargets {
            selection: TargetSelection {
                area: if self.wars {
                    TargetArea::RowIncludingUnselectable(BattleRow::Front)
                } else {
                    TargetArea::AllIncludingUnselectable
                },
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects,
        }
    }
}

fn compare(left: Expr, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(value),
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn control(id: &str, active: bool, immediate: bool) -> Effect {
    Effect::ControlSummon {
        id: id.into(),
        active,
        immediate,
    }
}

fn advance(fraction: f64) -> Effect {
    Effect::AdvanceAxes {
        target: SelfUnit,
        scope: AxisScope::Summons,
        fraction,
    }
}

fn each_enemy(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects,
    }
}

/// 依次选择仍有韧性的火弱点敌人、其他火弱点敌人和全体存活敌人。每段重新读取韧性。
fn random_hit(
    scene: &CharacterSetup<'_>,
    b: &CharacterBuild,
    ratio: f64,
    toughness: f64,
) -> Result<Vec<Effect>, String> {
    let hit = attack_hit(
        Fire,
        ContextTarget,
        AttackType::Insert,
        n(ratio),
        toughness,
        b.break_damage,
    );
    let random = Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit.clone(),
    };
    if !scene.has_natural_weaknesses() && b.break_damage.is_none() {
        return Ok(vec![random]);
    }
    let weak = Condition::ContextTargetHasWeakness { element: Fire };
    let valid = Condition::All {
        conditions: vec![
            weak.clone(),
            compare(
                Expr::TargetToughness {
                    target: ContextTarget,
                    ratio: false,
                },
                Comparison::Greater,
                0.,
            ),
        ],
    };
    let limit =
        u32::try_from(scene.max_wave_size().max(5)).map_err(|_| "too many Fuyuan targets")?;
    let fallback = select_hit(weak, limit, hit.clone(), vec![random]);
    Ok(select_hit(valid, limit, hit, fallback))
}

/// 在命中的候选中按序号等概率选取一个目标。候选为空时执行下一档选敌。
fn select_hit(
    valid: Condition,
    limit: u32,
    hit: Vec<Effect>,
    fallback: Vec<Effect>,
) -> Vec<Effect> {
    let mut choose = vec![DRAW.set(n(1.))];
    for size in 2..=limit {
        choose.push(when(
            compare(COUNT.read(), Comparison::Equal, f64::from(size)),
            vec![Effect::RandomInteger {
                key: DRAW.into(),
                min: 1,
                max: size,
            }],
        ));
    }
    choose.push(each_enemy(vec![when(
        valid.clone(),
        vec![
            DRAW.set(Expr::Subtract {
                left: DRAW.read().into(),
                right: n(1.).into(),
            }),
            when(compare(DRAW.read(), Comparison::Equal, 0.), hit),
        ],
    )]));
    vec![
        COUNT.set(n(0.)),
        each_enemy(vec![when(
            valid,
            vec![COUNT.set(Expr::Add {
                left: COUNT.read().into(),
                right: n(1.).into(),
            })],
        )]),
        Effect::Conditional {
            condition: compare(COUNT.read(), Comparison::Greater, 0.),
            then_effects: choose,
            else_effects: fallback,
        },
    ]
}

/// 构造浮元的追击。仅自然行动消耗本体的剩余次数。
fn fuyuan(
    scene: &CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    id: &str,
) -> Result<Action, String> {
    let mut effects = attack_hit(
        Fire,
        AllEnemies,
        AttackType::Insert,
        n(r.talent),
        10.,
        b.break_damage,
    );
    effects.extend(random_hit(scene, b, r.talent, 10.)?);
    if b.eidolons >= 6 {
        let extra = random_hit(scene, b, 0.5, 5.)?;
        for _ in 0..4 {
            effects.extend(extra.clone());
        }
    }
    effects.push(Effect::AttackFinish);
    effects.push(r.allies(vec![Effect::DispelLatest {
        kind: StatusKind::Debuff,
        target: ContextTarget,
    }]));
    effects.push(r.allies(vec![r.talent_heal.effect()]));
    if b.eidolons >= 4 {
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: if r.wars {
                    TargetArea::Row(BattleRow::Front)
                } else {
                    TargetArea::All
                },
                order: TargetOrder::LowestHp,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Healing(0.4, 0.).effect()],
        });
    }
    if r.back {
        effects.push(Effect::RegenerateEnergy {
            target: SelfUnit,
            amount: n(10.),
        });
    }
    if !r.wars {
        let mut retire = vec![control(id, false, false)];
        if b.eidolons >= 6 {
            retire.push(revoke(RES));
        }
        effects.push(when(
            Condition::OwnSummonTurn,
            vec![
                LEFT.set(Expr::Subtract {
                    left: LEFT.read().into(),
                    right: n(1.).into(),
                }),
                when(compare(LEFT.read(), Comparison::Equal, 0.), retire),
            ],
        ));
    }
    Ok(Action {
        id: FUYUAN.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    })
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    turns: u32,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    let debuff = key == DRUNK || key == DEF;
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: (turns > 0).then_some(Lifetime {
                    event: if key == TRACE_CD || key == WARS_CD {
                        BattleEvent::TurnStart
                    } else {
                        BattleEvent::TurnEnd
                    },
                    unit: TickUnit::Owner,
                    ticks: turns,
                }),
                properties,
            },
            debuff.then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Lingsha modifier {id}"))
}

fn conversion(b: &CharacterBuild, stat: Attribute, rate: f64) -> PropertyChange {
    let total = Expr::Add {
        left: n(b.break_damage.map_or(0., |p| p.break_effect)).into(),
        right: Expr::Attribute {
            stat: Attribute::BreakEffect,
            read: Read::Basic,
        }
        .into(),
    };
    PropertyChange {
        property: Property::conversion(stat),
        value: Expr::Multiply {
            left: Expr::Minimum {
                left: n(2.).into(),
                right: total.into(),
            }
            .into(),
            right: n(rate).into(),
        },
    }
}

fn low(target: Target, comparison: Comparison, fraction: f64) -> Condition {
    let health = |field| Expr::TargetHealth { target, field };
    Condition::Compare {
        left: health(TargetHealthField::Hp),
        comparison,
        right: Expr::Multiply {
            left: health(TargetHealthField::MaxHp).into(),
            right: n(fraction).into(),
        },
    }
}

fn lowest(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            order: TargetOrder::LowestHpRatio,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn auto_skill(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    register(scene, HOLD, 0, vec![])?;
    scene.auto_skip_with_modifier(SKILL.name(), HOLD.name());
    scene.auto_skip_below_sp(SKILL, 4);
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::NormalTurnStartEnd,
            vec![
                revoke(HOLD),
                lowest(
                    TargetArea::All,
                    vec![when(
                        Condition::All {
                            conditions: vec![
                                compare(LEFT.read(), Comparison::Greater, 1.),
                                low(ContextTarget, Comparison::Greater, 0.5),
                            ],
                        },
                        vec![grant(HOLD, SelfUnit)],
                    )],
                ),
            ],
        )
    });
    Ok(())
}

/// 行迹在友方失去生命时检查，赛季急救在敌方攻击完成后检查。两者分别计时。
fn emergency(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    id: &str,
) -> Result<(), String> {
    if !r.back && b.traces.b3 {
        register(scene, TRACE_CD, 2, vec![])?;
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::AllyHpLost,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::HasSummon { target: SelfUnit },
                        not(has(TRACE_CD, SelfUnit)),
                    ],
                },
                vec![lowest(
                    if r.wars {
                        TargetArea::Row(BattleRow::Front)
                    } else {
                        TargetArea::All
                    },
                    vec![when(
                        low(ContextTarget, Comparison::LessEqual, 0.6),
                        vec![grant(TRACE_CD, SelfUnit), control(id, true, true)],
                    )],
                )],
            )],
        ));
    }
    if r.wars {
        register(scene, WARS_CD, 1, vec![])?;
        let scan = lowest(
            TargetArea::RosterRow(BattleRow::Front),
            vec![when(
                low(ContextTarget, Comparison::Less, 0.5),
                vec![grant(WARS_CD, SelfUnit), control(id, true, true)],
            )],
        );
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::AttackCompleted,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EnemyAttackHitFront,
                        not(has(WARS_CD, SelfUnit)),
                        Condition::HasSummon { target: SelfUnit },
                    ],
                },
                vec![scan],
            )],
        ));
    }
    Ok(())
}

fn buffs(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    id: &str,
) -> Result<(), String> {
    let mut props = vec![change(Property::SummonRequiresUncontrolledOwner, 1.)];
    if !r.back && b.traces.b1 {
        props.push(conversion(
            b,
            Attribute::Attack,
            0.25 * scene.owner_base_attack(),
        ));
        props.push(conversion(b, Attribute::HealingBonus, 0.1));
    }
    if r.healing_bonus > 0. {
        props.push(change(
            Property::Bonus(Attribute::HealingBonus),
            r.healing_bonus,
        ));
    }
    if b.eidolons >= 1 {
        props.push(change(Property::BreakEfficiency, 0.5));
        register(
            scene,
            DEF,
            0,
            vec![change(Property::DefenseReductionTaken, 0.2)],
        )?;
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::BeforeBreak,
            vec![when(
                not(Condition::EventTargetInTeam),
                vec![grant(DEF, EventTarget)],
            )],
        ));
    }
    if b.eidolons >= 2 {
        register(
            scene,
            BREAK,
            3,
            vec![change(Property::Bonus(Attribute::BreakEffect), 0.4)],
        )?;
    }
    if b.eidolons >= 6 {
        register(
            scene,
            RES,
            0,
            vec![change(Property::Bonus(Attribute::Resistance), -0.2)],
        )?;
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::EnemyEntered,
            vec![when(
                Condition::HasSummon { target: SelfUnit },
                vec![grant(RES, EventTarget)],
            )],
        ));
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(b.owner, BattleEvent::Death, vec![revoke(RES)])
        });
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(
                b.owner,
                BattleEvent::Revive,
                vec![when(
                    Condition::HasSummon { target: SelfUnit },
                    vec![grant(RES, AllEnemies)],
                )],
            )
        });
    }
    register(scene, PASSIVE, 0, props)?;
    register(
        scene,
        DRUNK,
        2,
        vec![change(
            if r.wars {
                Property::Vulnerability
            } else {
                Property::BreakVulnerability
            },
            r.drunk,
        )],
    )?;
    let mut opening = vec![grant(PASSIVE, SelfUnit)];
    if b.technique && !r.back {
        opening.push(grant(DRUNK, AllEnemies));
    }
    if (r.wars || b.technique) && b.eidolons >= 6 {
        opening.push(grant(RES, AllEnemies));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    emergency(scene, b, r, id)
}

fn actions(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, r: &Rates, id: &str) {
    let mut skill = attack_hit(
        Fire,
        AllEnemies,
        AttackType::Direct,
        n(r.skill),
        10.,
        b.break_damage,
    );
    skill.push(Effect::AttackFinish);
    if !r.wars {
        skill.push(
            LEFT.set(Expr::Minimum {
                left: n(5.).into(),
                right: Expr::Add {
                    left: LEFT.read().into(),
                    right: n(3.).into(),
                }
                .into(),
            }),
        );
        skill.push(control(id, true, false));
        if b.eidolons >= 6 {
            skill.push(grant(RES, AllEnemies));
        }
    }
    skill.push(r.allies(vec![r.skill_heal.effect()]));
    skill.push(advance(0.2));
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!r.back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: skill,
    }];
    if !r.back {
        scene.prefer_common_attack(BASIC, Fire, [0, 50], false);
        let mut basic = attack_hit(
            Fire,
            AbilityTarget,
            AttackType::Direct,
            n(r.basic),
            10.,
            b.break_damage,
        );
        basic.push(Effect::AttackFinish);
        actions.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: if b.traces.b2 { 30. } else { 20. },
            effects: basic,
        });
    }
    let mut ult = vec![];
    if b.eidolons >= 2 {
        ult.push(grant(BREAK, Target::TeamAuraRecipients));
    }
    ult.push(grant(DRUNK, AllEnemies));
    ult.extend(attack_hit(
        Fire,
        AllEnemies,
        AttackType::Ultimate,
        n(r.ult),
        20.,
        b.break_damage,
    ));
    ult.push(Effect::AttackFinish);
    ult.push(r.allies(vec![r.ult_heal.effect()]));
    ult.push(if r.wars {
        control(id, true, true)
    } else {
        when(Condition::HasSummon { target: SelfUnit }, vec![advance(1.)])
    });
    actions.push(Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 110.,
        energy_gain: 5.,
        effects: ult,
    });
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
    scene.set_actions(actions);
}

/// 登记可控的浮元行动轴、被动和技能。秘技与赛季规则决定浮元是否随灵砂入场。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rates,
) -> Result<(), String> {
    let id = format!("{}.{}", FUYUAN.name(), b.owner.index());
    if !r.wars {
        scene.set_variable(LEFT, if b.technique { 3. } else { 0. })?;
        auto_skill(scene, b)?;
    }
    if scene.has_natural_weaknesses() || b.break_damage.is_some() {
        scene.declare_variable(COUNT)?;
        scene.declare_variable(DRAW)?;
    }
    let action = fuyuan(scene, b, &r, &id)?;
    scene.add_controlled_summon(
        TraditionalSummon {
            id: id.clone(),
            owner: b.owner,
            speed: r.speed,
            action,
        },
        r.wars || b.technique,
    )?;
    buffs(scene, b, &r, &id)?;
    actions(scene, b, &r, &id);
    Ok(())
}

/// 按本体参数登记灵砂。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_kit(scene, b, Rates::new(b))
}
