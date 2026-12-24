//! 4.8 1d1c113d0，AvatarSkillConfig 151101..104、151129，AvatarSkillTreeConfig
//! 1511101..103，Avatar_Nihilux_10_Ability 的 Skill21、PointB2 和 PointB3。
//! GridFight 覆写保留普通招式。151121 用作 Skill21 独立追击的本地动作 ID。
//! 两种形态的 Skill01 新增选敌阵型，Skill02 仍为 FriendSelect，排除自身和忆灵。
pub(crate) mod assembly;
use crate::{
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

pub(crate) mod debt;
mod rules;

use std::collections::BTreeMap;

/// 阿哈本体与玩法形态共用的动作、状态和变量键。
pub(crate) mod aha_keys {
    use crate::model::{ActionKey, ModifierKey, VariableKey};

    /// 令使状态。
    pub(crate) const EMANATOR: ModifierKey = ModifierKey::new("aha.emanator");
    /// 万相状态。
    pub(crate) const MANIFOLD: ModifierKey = ModifierKey::new("aha.manifold");
    /// 本轮笑点奖励的领取标记。
    pub(crate) const THRESHOLD: VariableKey = VariableKey::new(0, "aha.threshold");
    /// 上次终结技后是否已因队友治疗或护盾获得愿望。
    pub(super) const SUPPORT_USED: VariableKey = VariableKey::new(1, "aha.support_used");
    /// 天赋的全队暴击伤害加成。
    pub(crate) const CRIT: ModifierKey = ModifierKey::new("aha.crit");
    /// 普攻。
    pub(crate) const BASIC: ActionKey = ActionKey::new("151101");
    /// 指定令使的战技。
    pub(crate) const SKILL: ActionKey = ActionKey::new("151102");
    /// 终结技。
    pub(crate) const ULTIMATE: ActionKey = ActionKey::new("151103");
    /// 战技触发的独立追击。
    pub(crate) const FOLLOW_UP: ActionKey = ActionKey::new("151121");
    /// 本体按欢愉技等级结算的压轴。
    pub(super) const FINALE: ActionKey = ActionKey::new("151120");
}

/// 令使状态的诊断名称。
pub const AHA_EMANATOR: &str = aha_keys::EMANATOR.name();
/// 万相状态的诊断名称。
pub const AHA_MANIFOLD: &str = aha_keys::MANIFOLD.name();
/// 笑点奖励领取标记的诊断名称。
pub const AHA_THRESHOLD: &str = aha_keys::THRESHOLD.name();
/// 天赋暴伤加成的诊断名称。
pub const AHA_CRIT: &str = aha_keys::CRIT.name();
/// 普攻的诊断名称。
pub const AHA_BASIC: &str = aha_keys::BASIC.name();
/// 战技的诊断名称。
pub const AHA_SKILL: &str = aha_keys::SKILL.name();
/// 终结技的诊断名称。
pub const AHA_ULTIMATE: &str = aha_keys::ULTIMATE.name();
/// 战技追击的诊断名称。
pub const AHA_FOLLOW_UP: &str = aha_keys::FOLLOW_UP.name();

/// 整队组装生成的阿哈配置。技能等级已含星魂加级，基础伤害由队伍的阿哈时刻提供。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AhaBuild {
    /// 星魂数决定入场愿力、万相档位、队友好活当赏和首次终结技奖励。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub eidolons: u8,
    pub basic_level: u8,
    pub elation_level: u8,
    pub skill_level: u8,
    pub ultimate_level: u8,
    pub talent_level: u8,
    /// 追击时追加令使伤害并回复战技点。
    pub point_b1: bool,
    /// 每次终结技后，首次获得队友治疗或护盾时增加愿望。
    pub point_b2: bool,
    /// 开场行动提前，并按速度档位提高欢愉度。
    pub point_b3: bool,
    /// 按队员实例编号记录令使追加伤害的属性。
    pub ally_elements: BTreeMap<String, Element>,
    /// 组装方提供含装备修正的 DamageCarry 权重，同权重按编队顺序。
    pub carry_weights: BTreeMap<String, f64>,
    /// 启用韧性时传入我方击破面板，削韧按显示单位。
    pub break_damage: Option<BreakDamage>,
}

/// 星神上阵时登记的完整配置，基础形态和货币战争形态共用。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AhaStar {
    /// 本体技能、行迹、队友元素与选人权重。
    pub build: AhaBuild,
    /// 星神的队员实例编号。
    pub owner: String,
    /// 在参演者之后施放的压轴动作编号。
    pub finale: String,
    /// 货币战争形态启用扩展万相，允许后台参演者受提拔。
    pub extended_manifold: bool,

    /// 玩法形态额外赋予令使的欢愉度。
    pub emanator_elation: f64,
    /// 玩法形态额外赋予令使的暴击伤害。
    pub emanator_crit_damage: f64,
}

/// 组装时一次安装本体动作、状态、变量、开场效果和事件监听。
pub(crate) struct BaseKit {
    pub actions: Vec<Action>,
    pub modifiers: Vec<(ModifierKey, ModifierDefinition)>,
    pub variables: Vec<(VariableKey, f64)>,
    pub opening: Vec<Effect>,
    pub triggers: Vec<Trigger>,
}

/// 将固定数值写入效果表达式。
fn value(value: f64) -> Expr {
    Expr::Constant { value }
}
/// 为阿哈本人增加一点愿望。
fn wish() -> Effect {
    Effect::UltimateResource {
        amount: value(1.),
        target: Target::SelfUnit,
    }
}
/// 记录本次终结技前的援助奖励是否已领取。
fn support_used(n: f64) -> Effect {
    Effect::SetDynamicValue {
        key: aha_keys::SUPPORT_USED.into(),
        value: value(n),
        target: Target::SelfUnit,
    }
}
/// 以阿哈为持有者监听事件，由调用方限定事件主体和动作。
fn trigger(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}
/// 指定动作完成时为施放者增加一点愿望。
pub(crate) fn wish_after(owner: &str, id: ActionKey) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        action: Some(id.into()),
        ..trigger(owner, BattleEvent::ActionEnd, vec![wish()])
    }
}
/// 构造全局唯一增益，指定计时事件时按持有者的三次事件计时。
fn buff(
    id: ModifierKey,
    stats: &[(Attribute, f64)],
    tick: Option<BattleEvent>,
) -> (ModifierKey, ModifierDefinition) {
    (
        id,
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: tick.map(|event| Lifetime {
                event,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: stats
                .iter()
                .map(|&(stat, n)| PropertyChange {
                    property: Property::Bonus(stat),
                    value: value(n),
                })
                .collect(),
        },
    )
}
/// 向指定目标施加一层阿哈增益。
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: value(1.),
        target,
    }
}
/// 按普攻回点、战技耗点的规则构造本体动作。
fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}
/// 构造一段量子欢愉伤害，启用韧性时追加对应削韧。
fn segment(build: &AhaBuild, ratio: f64, amount: f64, target: Target) -> Vec<Effect> {
    let element = Element::Quantum;
    let mut effects = vec![Effect::ElationDamage {
        element,
        ratio,
        target,
    }];
    if let Some(break_damage) = build.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

/// 按一至十五级查表，将百分数换成倍率。
fn growth(level: u8) -> f64 {
    [
        20., 22., 24., 26., 28., 30., 32.5, 35., 37.5, 40., 42., 44., 46., 48., 50.,
    ][usize::from(level - 1)]
        / 100.
}

/// 本体压轴的十级倍率和基础分摊比例。
pub(crate) fn base_finale() -> Finale {
    Finale {
        id: aha_keys::FINALE,
        ratio: 0.6,
        share: 0.2,
    }
}
/// 压轴动作和愿望触发器共用同一个动作键。
pub(crate) struct Finale {
    pub id: ActionKey,
    /// 十级欢愉技的量子属性群攻倍率。
    pub ratio: f64,
    /// 群攻后按本次时刻累计伤害分摊的比例。
    pub share: f64,
}

impl Finale {
    /// 两种形态共用 Skill04_Phase02。群攻按等级成长，四魂将原分摊比例乘以 1.25。
    pub(crate) fn action(self, build: &AhaBuild) -> Action {
        let Self { id, ratio, share } = self;
        let ratio = ratio * (growth(build.elation_level) / growth(10));
        let share = if build.eidolons >= 4 {
            share * 1.25
        } else {
            share
        };
        Action {
            id: id.into(),
            kind: ActionKind::Elation,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects: vec![
                Effect::ElationDamage {
                    element: Element::Quantum,
                    ratio,
                    target: Target::AllEnemies,
                },
                Effect::SplitMomentDamage { ratio: share },
            ],
        }
    }
}

/// 由加级后的技能等级和行迹构造本体，压轴由各形态单独安装。
pub(crate) fn base(owner: &str, b: &AhaBuild) -> Result<BaseKit, String> {
    if !(1..=15).contains(&b.elation_level) {
        return Err("invalid elation level".into());
    }
    if !(1..=10).contains(&b.basic_level)
        || [b.skill_level, b.ultimate_level, b.talent_level]
            .iter()
            .any(|x| !(1..=15).contains(x))
    {
        return Err("invalid Aha skill level".into());
    }
    // 天赋暴伤、战技和终结技的各级参数可用同一张成长表换算。
    let skill = growth(b.skill_level);
    let ult = 0.4 + growth(b.ultimate_level) * 4.;
    let basic = action(
        aha_keys::BASIC,
        ActionKind::Basic,
        segment(
            b,
            (20. + 5. * f64::from(b.basic_level)) / 100.,
            10.,
            Target::AbilityTarget,
        ),
    );
    let cast = action(
        aha_keys::SKILL,
        ActionKind::Skill,
        vec![
            Effect::RemoveModifier {
                id: aha_keys::EMANATOR.into(),
                target: Target::AllAllies,
                from_any_source: true,
            },
            apply(aha_keys::EMANATOR, Target::AbilityTarget),
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(aha_keys::FOLLOW_UP.into()),
                target: Target::SelfUnit,
            },
        ],
    );
    let mut hit = segment(b, skill * 1.25, 10., Target::AllEnemies);
    if b.point_b1 {
        hit.push(Effect::EmanatorDamage { ratio: 0.2 });
        hit.push(Effect::SkillPoints { amount: value(1.) });
    }
    let follow = action(
        aha_keys::FOLLOW_UP,
        ActionKind::FollowUp,
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Elation,
            regarded_as: AhaStar::EMANATOR_ALIAS,
            effects: hit,
        }],
    );
    let mut effects = vec![
        Effect::AdvanceMoment { fraction: 0.2 },
        apply(aha_keys::MANIFOLD, Target::SelfUnit),
    ];
    effects.extend(segment(b, ult, 20., Target::AllEnemies));
    effects.push(Effect::Repeat {
        count: value(5.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: segment(b, ult * 0.3, 5., Target::ContextTarget),
        }],
    });
    let ultimate = action(
        aha_keys::ULTIMATE,
        ActionKind::Ultimate,
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Elation,
            regarded_as: AttackType::Ultimate,
            effects,
        }],
    );
    let mut triggers = vec![
        wish_after(owner, aha_keys::BASIC),
        wish_after(owner, aha_keys::SKILL),
        trigger(
            owner,
            BattleEvent::TurnStart,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: aha_keys::EMANATOR.into(),
                    target: Target::EventSource,
                },
                then_effects: vec![wish()],
                else_effects: vec![],
            }],
        ),
    ];
    let mut opening = Vec::new();
    if b.eidolons >= 1 {
        opening.push(Effect::UltimateResource {
            amount: value(5.),
            target: Target::SelfUnit,
        });
    }
    if b.point_b3 {
        opening.push(Effect::Advance {
            fraction: 0.3,
            target: Target::SelfUnit,
        });
    }
    if b.point_b2 {
        for event in [BattleEvent::Heal, BattleEvent::ShieldGained] {
            triggers.push(trigger(
                owner,
                event,
                vec![Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::EventFlag {
                                flag: EventFlag::TargetIsSelf,
                            },
                            Condition::EventSourceIsTeammate,
                            Condition::Compare {
                                left: Expr::Variable {
                                    key: aha_keys::SUPPORT_USED.into(),
                                },
                                comparison: Comparison::Equal,
                                right: value(0.),
                            },
                        ],
                    },
                    then_effects: vec![support_used(1.), wish()],
                    else_effects: vec![],
                }],
            ));
        }
        triggers.push(Trigger {
            subject: Some(owner.into()),
            action: Some(aha_keys::ULTIMATE.into()),
            ..trigger(owner, BattleEvent::ActionEnd, vec![support_used(0.)])
        });
    }
    // 151131 SkillAeon 的 OnAfterSkillUse 只在本场首次终结技后发放六魂奖励。
    if b.eidolons >= 6 {
        triggers.push(Trigger {
            subject: Some(owner.into()),
            action: Some(aha_keys::ULTIMATE.into()),
            uses: 1,
            ..trigger(
                owner,
                BattleEvent::ActionEnd,
                vec![
                    Effect::GainPunchlines { amount: 100. },
                    Effect::AdvanceMoment { fraction: 1. },
                ],
            )
        });
    }
    // AvatarSkillConfig 151129 的第二级由二魂解锁。
    let (crit, ignore) = if b.eidolons >= 2 {
        (0.20, 0.60)
    } else {
        (0.12, 0.30)
    };
    Ok(BaseKit {
        actions: vec![cast, basic, ultimate, follow],
        modifiers: vec![
            buff(
                aha_keys::EMANATOR,
                &[(Attribute::Elation, skill * 0.5)],
                None,
            ),
            buff(
                aha_keys::MANIFOLD,
                &[
                    (Attribute::CritRate, crit),
                    (Attribute::DefenseIgnore, ignore),
                ],
                Some(BattleEvent::TurnStart),
            ),
            buff(
                aha_keys::CRIT,
                &[(Attribute::CritDamage, growth(b.talent_level))],
                Some(BattleEvent::TurnEnd),
            ),
        ],
        variables: vec![(aha_keys::THRESHOLD, 0.), (aha_keys::SUPPORT_USED, 0.)],
        opening,
        triggers,
    })
}
