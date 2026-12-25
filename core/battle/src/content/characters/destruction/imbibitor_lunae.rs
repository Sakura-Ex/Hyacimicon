//! 丹恒·饮月（1213）的逐次强化、逆鳞、星魂和额外星魂。
//!
//! 依据 4.8.0（1d1c113d0）的 Avatar_DanHengIL_00_Ability、ComplexSkillAI、
//! AvatarSkillConfig、AvatarRankConfig、AvatarExRankConfig 和 AvatarSkillTreeConfig。
use crate::{
    content::characters::{attack_damage, attack_toughness, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetContextField},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

/// 腾荒按队员实例与此动作键监听饮月终结技。
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("imbibitor_lunae.ultimate");
const ENHANCE: ActionKey = ActionKey::new("imbibitor_lunae.skill");
const CANCEL: ActionKey = ActionKey::new("imbibitor_lunae.cancel");

/// 普攻以强化次数区分动作。上限随队伍战技点容量和逆鳞上限变化。
#[derive(Clone, Copy)]
struct BasicKey(u8);

impl From<BasicKey> for String {
    fn from(BasicKey(cost): BasicKey) -> Self {
        format!("imbibitor_lunae.basic.{cost}")
    }
}

/// 逆鳞由战技点替代规则优先扣除。
const SCALES: ModifierKey = ModifierKey::new("imbibitor_lunae.scales");
const HEART: ModifierKey = ModifierKey::new("imbibitor_lunae.heart");
const ROAR: ModifierKey = ModifierKey::new("imbibitor_lunae.roar");
const RESIST: ModifierKey = ModifierKey::new("imbibitor_lunae.control_res");
const WEAK: ModifierKey = ModifierKey::new("imbibitor_lunae.weak_crit");
const CHARGE: VariableKey = VariableKey::new(0, "imbibitor_lunae.e6");
const PIERCE: ModifierKey = ModifierKey::new("imbibitor_lunae.penetration");
const SPENT: VariableKey = VariableKey::new(1, "imbibitor_lunae.spent");
const EX_ATTACK: ActionKey = ActionKey::new("imbibitor_lunae.ex_rank");
const EX_ATTACK_COST: f64 = 5.;
const EX_BONUS: ModifierKey = ModifierKey::new("imbibitor_lunae.ex_bonus");
const IMG: Element = Element::Imaginary;

/// 玩法提供强化档位、基础倍率乘数和每点固定追加倍率。
pub(crate) struct Rules {
    /// 在本体三层与额外星魂一层之外增加的逆鳞容量。
    pub extra_cap: u8,
    /// 终结技额外获得的逆鳞，与二魂叠加。
    pub ultimate_extra: u8,
    /// 三次强化之后仍可预览的档数，由共享战技点上限和逆鳞容量决定。
    pub extra_costs: u8,
    /// 超过三点的每一点给主目标增加的固定攻击力倍率。
    pub main_per_point: f64,
    /// 超过三点的每一点给每名副目标增加的固定攻击力倍率。
    pub splash_per_point: f64,
    /// 强化普攻基础倍率的星级系数，先乘此值再加超额部分。
    pub enhanced_multiplier: f64,
    /// 每层叱咤的暴击伤害系数。
    pub skill_multiplier: f64,
    /// 玩法专属的回合、行动结束、消耗和受击监听。
    pub triggers: Vec<Trigger>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            extra_cap: 0,
            ultimate_extra: 0,
            extra_costs: 0,
            main_per_point: 0.,
            splash_per_point: 0.,
            enhanced_multiplier: 1.,
            skill_multiplier: 1.,
            triggers: vec![],
        }
    }
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn add(id: ModifierKey, stacks: f64) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(stacks),
        target: SelfUnit,
    }
}

/// 增加逆鳞，由修饰定义限制层数。
pub(crate) fn gain_scales(amount: f64) -> Effect {
    add(SCALES, amount)
}

fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SelfUnit,
    }
}

fn charge(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    }
}

fn charges() -> Expr {
    Expr::Variable { key: CHARGE.into() }
}

fn conditional(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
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

/// 逐目标应用虚数弱点暴伤，结算后立即移除，避免影响同段的其他目标。
fn hit(
    input: &CharacterBuild,
    target: Target,
    kind: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![];
    if input.traces.b3 {
        let weak = if target == AbilityTarget {
            Condition::AbilityTargetHasWeakness { element: IMG }
        } else {
            Condition::ContextTargetHasWeakness { element: IMG }
        };
        effects.push(conditional(weak, vec![add(WEAK, 1.)]));
    }
    effects.push(attack_damage(IMG, target, kind, n(ratio)));
    if input.traces.b3 {
        effects.push(remove(WEAK));
    }
    if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
        effects.push(attack_toughness(IMG, target, stance, break_damage));
    }
    effects
}

/// 同段的主目标和扩散目标共用一次亢心叠层时点。
fn segment(
    input: &CharacterBuild,
    mut effects: Vec<Effect>,
    kind: AttackType,
    main: (f64, f64),
    other: (f64, f64),
    all: bool,
) -> Vec<Effect> {
    effects.push(segment_hits(input, kind, main, other, all));
    effects.push(add(HEART, if input.eidolons >= 1 { 2. } else { 1. }));
    effects
}

/// 按主副目标分别结算一段的倍率与削韧。全体攻击按主目标标记选择倍率。
pub(crate) fn segment_hits(
    input: &CharacterBuild,
    kind: AttackType,
    main: (f64, f64),
    other: (f64, f64),
    all: bool,
) -> Effect {
    let mut effects = vec![];
    if all {
        effects.push(area(
            TargetArea::All,
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expr::TargetContext {
                        field: TargetContextField::IsPrimary,
                    },
                    comparison: Comparison::Equal,
                    right: n(1.),
                },
                then_effects: hit(input, ContextTarget, kind, main.0, main.1),
                else_effects: hit(input, ContextTarget, kind, other.0, other.1),
            }],
        ));
    } else {
        effects.extend(hit(input, AbilityTarget, kind, main.0, main.1));
        if other.0 > 0. {
            effects.push(area(
                TargetArea::Splash,
                hit(input, ContextTarget, kind, other.0, other.1),
            ));
        }
    }
    Effect::AttackSegment { effects }
}

/// 第四次强化起使用 Skill14，最后四段覆盖其他全部敌人。
fn basic(input: &CharacterBuild, rules: &Rules, key @ BasicKey(cost): BasicKey) -> Action {
    let tier = cost.min(3);
    let level = input.levels.basic + u8::from(input.eidolons >= 3);
    let growth = 1. + 0.2 * f64::from(level - 1);
    let multiplier = if cost == 0 {
        1.
    } else {
        rules.enhanced_multiplier
    };
    let extra = f64::from(cost - tier);
    let mut effects = vec![];
    // Rank06_ImaginaryPenetrate 的命中与移除回调都按技能名匹配 Skill13。
    let pierce = input.eidolons >= 6 && cost == 3;
    if pierce {
        effects.push(add(PIERCE, 1.));
    }
    // Skill01/11 使用 HitSplitRatio，Skill12/13/14 主目标在
    // DamagePercentage 和 StanceValue 内分别乘相同的分段权重。
    let (weights, energy, stance, base, splash): (&[f64], f64, f64, f64, f64) = match tier {
        0 => (&[0.3, 0.7], 20., 10., 0.5, 0.),
        1 => (&[0.33, 0.33, 0.34], 30., 20., 1.3, 0.),
        2 => (&[0.2; 5], 35., 30., 1.9, 0.3),
        _ => (
            &[0.142, 0.142, 0.142, 0.142, 0.142, 0.142, 0.148],
            40.,
            40.,
            2.5,
            0.9,
        ),
    };
    // Skill14 在当前普攻等级的倍率上加固定值，副目标再按 HitSplitRatio 四等分。
    let main = growth * base * multiplier + extra * rules.main_per_point;
    let other = growth * splash * multiplier + extra * rules.splash_per_point;
    for (i, &weight) in weights.iter().enumerate() {
        if i >= 3 {
            effects.push(add(ROAR, 1.));
        }
        let splash = match (tier, i) {
            (2, 3..) => (other / 2., 5.),
            (3, 3..) => (other / 4., 5.),
            _ => (0., 0.),
        };
        effects = segment(
            input,
            effects,
            AttackType::Direct,
            (main * weight, stance * weight),
            splash,
            cost > 3 && i >= 3,
        );
    }
    if pierce {
        effects.push(remove(PIERCE));
        effects.push(charge(n(0.)));
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: key.into(),
        kind: ActionKind::Basic,
        sp_cost: cost,
        sp_gain: u8::from(cost == 0),
        energy_cost: 0.,
        energy_gain: energy,
        effects,
    }
}

/// 终结技三段扩散后获得逆鳞，二魂额外获得一层并使行动提前。
fn ultimate(input: &CharacterBuild, rules: &Rules) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    let factor = 1. + growth(level) / 15.;
    let mut effects = vec![];
    for weight in [0.3, 0.3, 0.4] {
        effects = segment(
            input,
            effects,
            AttackType::Ultimate,
            (1.8 * factor * weight, 20. * weight),
            (0.84 * factor * weight, 20. * weight),
            false,
        );
    }
    effects.push(Effect::AttackFinish);
    let advanced = input.eidolons >= 2;
    effects.push(gain_scales(
        2. + f64::from(rules.ultimate_extra) + if advanced { 1. } else { 0. },
    ));
    if advanced {
        effects.push(Effect::Advance {
            fraction: 1.,
            target: SelfUnit,
        });
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    }
}

fn spent() -> Expr {
    Expr::Variable { key: SPENT.into() }
}

fn set_spent(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: SPENT.into(),
        target: SelfUnit,
        value,
    }
}

fn ex_attack_ready() -> Condition {
    Condition::Compare {
        left: spent(),
        comparison: Comparison::GreaterEqual,
        right: n(EX_ATTACK_COST),
    }
}

fn request_ex_attack() -> Effect {
    conditional(
        ex_attack_ready(),
        vec![Effect::RequestUniqueFollowUp {
            action: EX_ATTACK.into(),
            inherit_primary: false,
        }],
    )
}

/// 额外星魂追击在出手时扣除累计点数。六段全体攻击同时视为普攻。
fn ex_attack(input: &CharacterBuild) -> Action {
    let mut hits = vec![];
    for weight in [0.16, 0.16, 0.16, 0.16, 0.16, 0.2] {
        hits.push(Effect::AttackSegment {
            effects: vec![area(
                TargetArea::All,
                hit(
                    input,
                    ContextTarget,
                    AttackType::Insert,
                    5. * weight,
                    10. * weight,
                ),
            )],
        });
        hits.push(add(HEART, if input.eidolons >= 1 { 2. } else { 1. }));
    }
    Action {
        id: EX_ATTACK.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            set_spent(Expr::Subtract {
                left: Box::new(spent()),
                right: Box::new(n(EX_ATTACK_COST)),
            }),
            add(EX_BONUS, 1.),
            Effect::WithAttackTypeAlias {
                original: AttackType::Insert,
                regarded_as: AttackType::Direct,
                effects: hits,
            },
            Effect::AttackFinish,
            gain_scales(1.),
            Effect::Energy {
                amount: 5.,
                target: SelfUnit,
            },
        ],
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    property: Option<(Property, Expr)>,
    max_stacks: u32,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties: property
                    .into_iter()
                    .map(|(property, value)| PropertyChange { property, value })
                    .collect(),
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                stack_mode: StackMode::AddBySource,
                max_stacks,
            },
            None,
        )
        .map_err(|id| format!("conflicting Imbibitor Lunae modifier {id:?}"))
}

/// 安装本体，强化上限为三次。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    install_with(scene, input, Rules::default())
}

/// 共用基础动作与养成，玩法通过规则补充倍率、上限和事件监听。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    rules: Rules,
) -> Result<(), String> {
    let owner = scene.owner().to_owned();
    let selection = BasicEnhancement {
        enhance: ENHANCE.into(),
        cancel: CANCEL.into(),
    };
    if scene.has_ultimate_resource() || !scene.register_basic_enhancement(SCALES.name(), selection)
    {
        return Err(format!(
            "conflicting Imbibitor Lunae resources for {owner:?}"
        ));
    }
    register(
        scene,
        SCALES,
        None,
        3 + u32::from(rules.extra_cap) + u32::from(input.ex_rank),
        None,
    )?;
    let talent = input.levels.talent + 2 * u8::from(input.eidolons >= 5);
    let skill = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    register(
        scene,
        HEART,
        Some((Property::DamageBonus, n(0.05 + 0.005 * growth(talent)))),
        if input.eidolons >= 1 { 10 } else { 6 },
        Some(1),
    )?;
    register(
        scene,
        ROAR,
        Some((
            Property::CritDamage,
            n((0.06 + 0.006 * growth(skill)) * rules.skill_multiplier),
        )),
        4,
        Some(if input.eidolons >= 4 { 2 } else { 1 }),
    )?;
    let trigger = |event, subject, effects| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    let mut opening = vec![];
    if input.ex_rank {
        register(
            scene,
            EX_BONUS,
            Some((Property::DamageBonus, n(2.4))),
            1,
            Some(3),
        )?;
        scene.set_variable(SPENT, 0.)?;
        let payment = set_spent(Expr::Add {
            left: Box::new(spent()),
            right: Box::new(Expr::Event {
                field: EventValue::ResourceAmount,
            }),
        });
        scene.add_trigger(trigger(
            BattleEvent::SkillPointsSpent,
            None,
            vec![conditional(
                Condition::Any {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::SourceIsSelf,
                        },
                        Condition::EventSourceIsTeammate,
                    ],
                },
                vec![payment, request_ex_attack()],
            )],
        ));
        // 保留支付和开波时的排队顺序，其他时点由持续监听复查余量。
        scene.add_trigger(trigger(
            BattleEvent::WaveStart,
            None,
            vec![request_ex_attack()],
        ));
        scene.add_persistent_listener(
            ex_attack_ready(),
            PersistentResponse::FollowUp {
                action: EX_ATTACK.into(),
            },
        );
        scene.add_trigger(trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![set_spent(n(0.))],
        ));
    }
    if input.traces.b1 {
        opening.push(Effect::Energy {
            amount: 15.,
            target: SelfUnit,
        });
    }
    if input.traces.b2 {
        register(
            scene,
            RESIST,
            Some((Property::ControlRes, n(0.35))),
            1,
            None,
        )?;
        opening.push(add(RESIST, 1.));
        scene.add_trigger(trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            vec![add(RESIST, 1.)],
        ));
    }
    if input.traces.b3 {
        register(scene, WEAK, Some((Property::CritDamage, n(0.24))), 1, None)?;
    }
    if input.eidolons >= 6 {
        scene.set_variable(CHARGE, 0.)?;
        register(
            scene,
            PIERCE,
            Some((
                Property::ElementResistancePenetration(IMG),
                Expr::Multiply {
                    left: Box::new(n(0.2)),
                    right: Box::new(charges()),
                },
            )),
            1,
            None,
        )?;
        let next = Expr::Minimum {
            left: Box::new(n(3.)),
            right: Box::new(Expr::Add {
                left: Box::new(charges()),
                right: Box::new(n(1.)),
            }),
        };
        scene.add_trigger(trigger(
            BattleEvent::ActionEnd,
            None,
            vec![conditional(
                Condition::All {
                    conditions: vec![
                        Condition::EventSourceIsTeammate,
                        Condition::ActionKind {
                            kind: ActionKind::Ultimate,
                        },
                    ],
                },
                vec![charge(next)],
            )],
        ));
        scene.add_trigger(trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![charge(n(0.))],
        ));
    }
    let max_cost = 3u8
        .checked_add(rules.extra_costs)
        .ok_or("too many enhanced basic tiers")?;
    let control = |id: ActionKey| Action {
        id: id.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![],
    };
    // 自动优先强化，其次确认当前普攻。取消留给手动选择。
    let mut actions = vec![control(ENHANCE)];
    for cost in 0..=max_cost {
        let key = BasicKey(cost);
        let (single, weights) = match cost {
            0 => (SingleAttackScoring::HighHealth, [20, 40, 0]),
            1 => (SingleAttackScoring::HealthWithStrength, [20, 40, 0]),
            _ => (SingleAttackScoring::MidHealthWithStrength, [5, 5, 70]),
        };
        let action = basic(input, &rules, key);
        scene.score_enemy_attack(&action, IMG, weights, single);
        actions.push(action);
    }
    // Ultra_Common_SingleAttack 的分值为普通生命曲线的十倍，权重为 0.1。
    let ultimate = ultimate(input, &rules);
    scene.score_enemy_attack(&ultimate, IMG, [50, 0, 50], SingleAttackScoring::MidHealth);
    actions.push(control(CANCEL));
    actions.push(ultimate);
    if input.ex_rank {
        actions.push(ex_attack(input));
        scene.set_insert_ability_priority(EX_ATTACK.name(), InsertAbilityPriority::Attack);
    }
    scene.set_actions(actions);
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            vec![
                gain_scales(1.),
                Effect::AttackSegment {
                    effects: vec![area(
                        TargetArea::All,
                        hit(input, ContextTarget, AttackType::Maze, 1.2, 0.),
                    )],
                },
                Effect::AttackFinish,
            ],
        );
    }
    scene.add_triggers(rules.triggers);
    Ok(())
}
