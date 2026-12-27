//! 海瑟音（1410）的攻击、海妖在欢唱与结界。
//!
//! 依据 4.8.0 TurnBasedGameData@1d1c113d0 的 AvatarSkillConfig 141001–04、07，
//! AvatarSkillTreeConfig 1410101–03、AvatarRankConfig 141001–06 和
//! Avatar_Harscyline_00_Ability。每个受击者独立抽取状态、累计结界次数。

use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("hysilens.basic");
const SKILL: ActionKey = ActionKey::new("hysilens.skill");
const ULTIMATE: ActionKey = ActionKey::new("hysilens.ultimate");
const COVERED: ModifierKey = ModifierKey::new("hysilens.covered");
const VULNERABILITY: ModifierKey = ModifierKey::new("hysilens.vulnerability");
/// 结界存在期间用于同步本体和后台二魂的持有者状态。
pub(crate) const ZONE: ModifierKey = ModifierKey::new("hysilens.zone");
const FIELD: ModifierKey = ModifierKey::new("hysilens.zone_debuff");
const PENDING: ModifierKey = ModifierKey::new("hysilens.pending");
const PEARLS: ModifierKey = ModifierKey::new("hysilens.pearls");
const SHARE: ModifierKey = ModifierKey::new("hysilens.shared_pearls");
const AMPLIFY: ModifierKey = ModifierKey::new("hysilens.amplify");
const DRAW: VariableKey = VariableKey::new(0, "hysilens.draw");
const RESOLVING: VariableKey = VariableKey::new(1, "hysilens.resolving");

/// 顺序与随机模板一致。第二列为天赋，第三列为一魂独立的同属性状态。
const DOTS: [(Element, ModifierKey, ModifierKey); 4] = [
    (
        Element::Physical,
        ModifierKey::new("hysilens.bleed"),
        ModifierKey::new("hysilens.bleed_e1"),
    ),
    (
        Element::Thunder,
        ModifierKey::new("hysilens.shock"),
        ModifierKey::new("hysilens.shock_e1"),
    ),
    (
        Element::Fire,
        ModifierKey::new("hysilens.burn"),
        ModifierKey::new("hysilens.burn_e1"),
    ),
    (
        Element::Wind,
        ModifierKey::new("hysilens.wind_shear"),
        ModifierKey::new("hysilens.wind_shear_e1"),
    ),
];

/// 本体与玩法共用的倍率。倍率以攻击力的倍数表示，减防与易伤使用小数。
pub(crate) struct Rates {
    /// 普攻两段的合计倍率。
    pub(crate) basic: f64,
    /// 战技对每个目标的倍率。
    pub(crate) skill: f64,
    /// 战技易伤的加算比例。
    pub(crate) vulnerability: f64,
    /// 终结技群攻倍率。
    pub(crate) ultimate: f64,
    /// 结界削减的防御比例。
    pub(crate) defense: f64,
    /// 单笔结界伤害倍率，未计入六魂及玩法成长。
    pub(crate) zone: f64,
    /// 每层天赋倍率，同时作为裂伤的攻击力上限。
    pub(crate) dot: f64,
    /// 终结技引爆倍率，零表示跳过引爆。
    pub(crate) detonation: f64,
}

impl Rates {
    /// 三魂加普攻、终结技，五魂加战技、天赋。结界和天赋的前十级分段成长。
    pub(crate) fn new(input: &CharacterBuild) -> Self {
        let l = input.levels;
        let e3 = u8::from(input.eidolons >= 3);
        let e5 = u8::from(input.eidolons >= 5);
        let skill = growth(l.skill + 2 * e5);
        let ult = l.ultimate + 2 * e3;
        let talent = l.talent + 2 * e5;
        let curve = |level: u8| match level {
            1..=6 => 0.32 + 0.0528 * f64::from(level - 1),
            7 => 0.632,
            8 => 0.68,
            9 => 0.74,
            _ => 0.8 + 0.04 * f64::from(level - 10),
        };
        Self {
            basic: 0.5 + 0.1 * f64::from(l.basic + e3 - 1),
            skill: 0.7 + 0.07 * skill,
            vulnerability: 0.1 + 0.01 * skill,
            ultimate: 1.2 + 0.08 * growth(ult),
            defense: 0.15 + 0.01 * growth(ult),
            zone: curve(ult),
            dot: curve(talent) * 0.3125,
            detonation: if input.traces.b2 { 1.5 } else { 0. },
        }
    }
}

/// 顺序检查伤害事件的来源、类型、结界和递归保护。
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
/// 检查当前目标是否缺少指定状态。
fn absent(key: ModifierKey, target: Target) -> Condition {
    Condition::Not {
        condition: Box::new(has(key, target)),
    }
}
/// 抽取结果与结界结算标记均保存为精确的非负整数。
fn equals(key: VariableKey, value: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
        comparison: Comparison::Equal,
        right: n(value),
    }
}
/// 按阵位遍历可选敌人，循环内的 ContextTarget 始终指向该名敌人。
fn each(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects,
    }
}

/// 先依据四个原始状态形成候选集，再做一次等概率抽取。四种齐全时重新开放全部候选。
/// 一魂在同一分支另做基础概率判定，副本不参与缺种判断。
fn draw(target: Target, duplicate: bool) -> Vec<Effect> {
    /// 用四位掩码记录缺失的天赋状态，在组装时生成各候选集的抽取分支。
    fn choose(mask: usize, index: usize, target: Target) -> Vec<Effect> {
        if index < DOTS.len() {
            return vec![Effect::Conditional {
                condition: absent(DOTS[index].1, target),
                then_effects: choose(mask | (1 << index), index + 1, target),
                else_effects: choose(mask, index + 1, target),
            }];
        }
        let mut choices: Vec<_> = (0..DOTS.len())
            .filter(|i| mask == 0 || mask & (1 << i) != 0)
            .collect();
        if choices.len() == 1 {
            return vec![DRAW.set(n(choices[0] as f64))];
        }
        // 随机效果按键写入海瑟音的抽取结果，后续映射直接读写同一槽。
        let mut effects = vec![Effect::RandomInteger {
            key: DRAW.into(),
            min: 0,
            max: choices.len() as u32 - 1,
        }];
        // 候选序号始终不大于实际属性下标。逆序映射可避免新值再次命中。
        while let Some(i) = choices.pop() {
            let rank = choices.len();
            if rank != i {
                effects.push(when(equals(DRAW, rank as f64), vec![DRAW.set(n(i as f64))]));
            }
        }
        effects
    }
    let mut effects = choose(0, 0, target);
    for (index, &(_, primary, extra)) in DOTS.iter().enumerate() {
        let mut apply = vec![grant(primary, target)];
        if duplicate {
            apply.push(grant(extra, target));
        }
        effects.push(when(equals(DRAW, index as f64), apply));
    }
    effects
}

/// 将计时事件和计时单位绑定，区分目标跳伤与海瑟音自己的回合。
fn lifetime(event: BattleEvent, unit: TickUnit, ticks: u32) -> Option<Lifetime> {
    Some(Lifetime { event, unit, ticks })
}

/// 易伤和天赋逐目标做基础命中判定。结界与计数器单独管理生命周期。
fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
    max_stacks: u32,
    debuff: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks,
                properties,
                lifetime,
            },
            debuff.then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: Some(Chance::Base(1.)),
            }),
        )
        .map_err(|id| format!("conflicting Hysilens modifier {id}"))
}

/// 珍珠的琴弦按来源基本区的效果命中实时换算。超过六成的部分每满一成提高 15%。
fn pearls() -> PropertyChange {
    let hit = Expr::Attribute {
        stat: Attribute::EffectHit,
        read: Read::Basic,
    };
    let steps = Expr::Floor {
        value: Expr::Multiply {
            left: hit.into(),
            right: n(10.).into(),
        }
        .into(),
    };
    let extra = Expr::Subtract {
        left: steps.into(),
        right: n(6.).into(),
    };
    let limited = Expr::Minimum {
        left: n(6.).into(),
        right: Expr::Maximum {
            left: extra.into(),
            right: n(0.).into(),
        }
        .into(),
    };
    PropertyChange {
        property: Property::Conversion {
            target: Attribute::DamageBonus,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: limited.into(),
            right: n(0.15).into(),
        },
    }
}

/// 每次展开时刷新结界和所有场上敌人的减益，按行迹和星魂恢复战技点、同步增伤。
fn reveal(refund: bool, share: bool) -> Vec<Effect> {
    let mut effects = vec![
        grant(ZONE, SelfUnit),
        grant(FIELD, Target::EnemyAuraRecipients),
    ];
    if refund {
        effects.push(Effect::SkillPoints { amount: n(1.) });
    }
    if share {
        effects.extend(share_pearls());
    }
    effects
}

/// 4.8 本体 Ability 第 2453 行。全队光环包含暂时不可选的队友和忆灵，排除战斗事件。
/// 移除本人名下的共享效果，保留自身行迹提供的增伤。
fn share_pearls() -> Vec<Effect> {
    vec![
        grant(SHARE, Target::TeamAuraRecipients),
        Effect::RemoveModifier {
            id: SHARE.into(),
            target: SelfUnit,
            from_any_source: false,
        },
    ]
}

/// 普攻两段各半。战技先判定易伤，终结技先刷新结界再攻击并引爆已有状态。
fn actions(input: &CharacterBuild, r: &Rates, back: bool, deploy: Vec<Effect>) -> Vec<Action> {
    let hit = |target, kind, ratio, stance| {
        attack_hit(
            Element::Physical,
            target,
            kind,
            n(ratio),
            stance,
            input.break_damage,
        )
    };
    let mut skill = vec![grant(VULNERABILITY, AllEnemies)];
    skill.extend(hit(AllEnemies, AttackType::Direct, r.skill, 10.));
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: skill,
    }];
    if !back {
        let mut basic = hit(AbilityTarget, AttackType::Direct, r.basic * 0.5, 5.);
        basic.extend(hit(AbilityTarget, AttackType::Direct, r.basic * 0.5, 5.));
        actions.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: basic,
        });
    }
    let mut ultimate = deploy;
    ultimate.extend(hit(AllEnemies, AttackType::Ultimate, r.ultimate, 20.));
    if r.detonation > 0. {
        ultimate.push(Effect::Detonate {
            ratio: r.detonation,
            element: None,
            target: AllEnemies,
        });
    }
    actions.push(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 110.,
        energy_gain: 5.,
        effects: ultimate,
    });
    actions
}

/// 本体自动战技在两点起优先补易伤，五点起忽略覆盖情况。
/// 选招前遍历当前可选敌人，任一目标缺少易伤即移除全覆盖标记。
fn automatic(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    register(scene, COVERED, vec![], None, 1, false)?;
    for event in [BattleEvent::NormalTurnStartEnd, BattleEvent::ExtraTurnStart] {
        scene.add_trigger(Trigger {
            subject: Some(input.owner.into()),
            ..Trigger::new(
                input.owner,
                event,
                vec![
                    grant(COVERED, SelfUnit),
                    each(vec![when(
                        absent(VULNERABILITY, ContextTarget),
                        vec![revoke(COVERED)],
                    )]),
                ],
            )
        });
    }
    scene.prefer_common_attack(BASIC, Element::Physical, [30, 30], false);
    scene.auto_marked_attack(
        SKILL,
        AutoMarkedAttack {
            coverage: None,
            attack: BASIC.into(),
            modifier: VULNERABILITY.into(),
            by_sp: vec![0., 0., 500.],
            by_count: vec![0.],
        },
    );
    scene.auto_skip_with_modifier(SKILL.name(), COVERED.name());
    scene.auto_skip_below_sp(SKILL, 5);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
    Ok(())
}

/// 将本体技能和星魂组装到当前实例，开场能量交给注册表处理。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_kit(scene, input, Rates::new(input), None, 0., false)
}

/// 安装共用天赋和结界。玩法传入结界的额外倍率表达式、单次回能与后台标记。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    r: Rates,
    bonus: Option<Expr>,
    energy: f64,
    back: bool,
) -> Result<(), String> {
    let rank = input.eidolons;
    let share = rank >= 2 && input.traces.b3;
    let refund = input.traces.b1;
    let death = lifetime(BattleEvent::Death, TickUnit::Source, 1);
    let limit = if rank >= 6 { 12 } else { 8 };
    scene.set_variable(DRAW, 0.)?;
    scene.set_variable(RESOLVING, 0.)?;
    register(
        scene,
        VULNERABILITY,
        vec![change(Property::Vulnerability, r.vulnerability)],
        lifetime(BattleEvent::TurnEnd, TickUnit::Owner, 3),
        1,
        true,
    )?;
    for (element, primary, extra) in DOTS {
        let property = if element == Element::Physical {
            Property::CappedBleed { max_hp_percent: 20 }
        } else {
            Property::Dot(element)
        };
        for key in [primary, extra]
            .into_iter()
            .take(1 + usize::from(rank >= 1))
        {
            register(
                scene,
                key,
                vec![change(property, r.dot)],
                lifetime(BattleEvent::NormalTurnStartEnd, TickUnit::Owner, 2),
                if element == Element::Wind { 5 } else { 1 },
                true,
            )?;
        }
    }
    let mut field = vec![
        change(Property::AttackAddedRatio, -0.15),
        change(Property::DefenseReductionTaken, r.defense),
    ];
    if rank >= 4 {
        field.push(change(Property::Bonus(Attribute::Resistance), -0.2));
    }
    register(scene, FIELD, field, death.clone(), 1, false)?;
    register(
        scene,
        ZONE,
        vec![],
        lifetime(BattleEvent::TurnStart, TickUnit::Owner, 3),
        1,
        false,
    )?;
    register(scene, PENDING, vec![], death.clone(), limit, false)?;
    let mut opening = vec![];
    if rank >= 1 {
        register(
            scene,
            AMPLIFY,
            vec![change(Property::IndependentDotBonus, 0.16)],
            None,
            1,
            false,
        )?;
        opening.push(grant(AMPLIFY, SelfUnit));
    }
    if input.traces.b3 {
        register(scene, PEARLS, vec![pearls()], None, 1, false)?;
        opening.push(grant(PEARLS, SelfUnit));
    }
    scene.add_trigger(Trigger {
        subject: Some(input.owner.into()),
        ..Trigger::new(input.owner, BattleEvent::Death, vec![revoke(ZONE)])
    });
    let mut clear = vec![revoke(FIELD), revoke(PENDING)];
    if share {
        register(scene, SHARE, vec![pearls()], death, 1, false)?;
        clear.push(revoke(SHARE));
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(Trigger::new(
                input.owner,
                event,
                vec![when(has(ZONE, SelfUnit), share_pearls())],
            ));
        }
    }
    scene.add_trigger(Trigger {
        subject: Some(input.owner.into()),
        ..Trigger::new(
            input.owner,
            BattleEvent::TurnStart,
            vec![when(absent(ZONE, SelfUnit), clear)],
        )
    });
    for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
        scene.add_trigger(Trigger::new(
            input.owner,
            event,
            vec![when(has(ZONE, SelfUnit), vec![grant(FIELD, EventTarget)])],
        ));
    }
    let deploy = reveal(refund, share);
    if refund {
        opening.extend(deploy.clone());
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            vec![Effect::Repeat {
                count: n(2.),
                effects: vec![each(draw(ContextTarget, rank >= 1))],
            }],
        );
    }
    scene.add_trigger(Trigger::new(
        input.owner,
        BattleEvent::BeforeFirstHit,
        vec![when(
            Condition::EventSourceInTeam,
            draw(EventTarget, rank >= 1),
        )],
    ));
    // 每个目标有自己的计数器，击破持续伤害与技能引爆共用伤害事件。
    let dot = Condition::Any {
        conditions: DOTS
            .iter()
            .map(|&(element, _, _)| Condition::DotElement { element })
            .collect(),
    };
    scene.add_trigger(Trigger::new(
        input.owner,
        BattleEvent::DamageResolved,
        vec![when(
            all(vec![
                Condition::TeamDamageToEnemy,
                dot,
                has(FIELD, EventTarget),
                equals(RESOLVING, 0.),
            ]),
            vec![grant(PENDING, EventTarget)],
        )],
    ));
    let ratio = r.zone + if rank >= 6 { 0.2 } else { 0. };
    let mut tick = vec![match bonus {
        None => Effect::InstantDot {
            element: Element::Physical,
            ratio,
            target: ContextTarget,
        },
        Some(extra) => Effect::DynamicInstantDot {
            element: Element::Physical,
            ratio: Expr::Add {
                left: n(ratio).into(),
                right: extra.into(),
            },
            target: ContextTarget,
        },
    }];
    if energy > 0. {
        tick.push(Effect::Energy {
            target: SelfUnit,
            amount: energy,
        });
    }
    // Repeat 在循环入口固定笔数。清算期间的结界伤害仍派发事件，但不再次累计。
    // 4.8 本体 Ability 第 2360–2395 行。暂时不可选的敌人也在本次窗口结算并清空计数。
    let flush = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AllIncludingUnselectable,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![when(
            has(PENDING, ContextTarget),
            vec![
                RESOLVING.set(n(1.)),
                Effect::Repeat {
                    count: Expr::ModifierStacks {
                        id: PENDING.into(),
                        target: ContextTarget,
                    },
                    effects: vec![when(has(PENDING, ContextTarget), tick)],
                },
                Effect::RemoveModifier {
                    id: PENDING.into(),
                    from_any_source: false,
                    target: ContextTarget,
                },
                RESOLVING.set(n(0.)),
            ],
        )],
    };
    for event in [BattleEvent::AfterAttack, BattleEvent::NormalTurnStartEnd] {
        scene.add_trigger(Trigger::new(
            input.owner,
            event,
            vec![when(has(ZONE, SelfUnit), vec![flush.clone()])],
        ));
    }
    if !back {
        automatic(scene, input)?;
    }
    scene.set_actions(actions(input, &r, back, deploy));
    Ok(())
}
