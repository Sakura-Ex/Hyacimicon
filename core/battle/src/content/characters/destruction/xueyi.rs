//! 4.8.0（1d1c113d0） Avatar_Xueyi_00_Ability、AvatarSkillConfig 121401–03/07、
//! AvatarSkillTreeConfig 1214101–02、AvatarRankConfig 121403–05。
//! AvatarExRankConfig 无 1214 条目。玩法判官天平由前台形态安装。
mod karma;
mod targeting;

use crate::{
    content::characters::{attack_damage, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("xueyi.basic");
const SKILL: ActionKey = ActionKey::new("xueyi.skill");
const ULTIMATE: ActionKey = ActionKey::new("xueyi.ultimate");

const CONVERSION: ModifierKey = ModifierKey::new("xueyi.break_conversion");
const PASSIVE: ModifierKey = ModifierKey::new("xueyi.break_bonus");
const E4: ModifierKey = ModifierKey::new("xueyi.e4");
const BONUS: ModifierKey = ModifierKey::new("xueyi.ultimate_bonus");
const TRACE: ModifierKey = ModifierKey::new("xueyi.high_toughness");
const TECHNIQUE: ActionKey = ActionKey::new("xueyi.technique");

/// 本体和玩法前台共用的攻击参数与触发规则。
pub(crate) struct Rules {
    /// 每次弹射的一级倍率，已计入判官天平。
    pub bounce_ratio: f64,
    /// 收尾全攻的一级倍率，本体没有收尾全攻。
    pub finisher_ratio: Option<f64>,
    /// 追击额外击破效率。
    pub follow_up_efficiency: f64,
    /// 追击每次命中的基础削韧。
    pub follow_up_toughness: f64,
    /// 每次追击的弹射次数。
    pub bounce_hits: u8,
    /// 玩法天赋常驻的击破特攻加成。
    pub break_bonus: Option<f64>,
    /// 非量子弱点的削韧比例，终结技与二魂追击取满值。
    pub ignore_weakness: f64,
    /// 一级终结技倍率。
    pub ultimate_base: f64,
    /// 终结技每个成长单位增加的倍率。
    pub ultimate_step: f64,
    /// 终结技削韧增伤系数。
    pub bonus_multiplier: f64,
    /// 终结技攻击结算后执行的玩法效果。
    pub after_ultimate: Vec<Effect>,
    /// 队友单次攻击削韧时获得的恶报总层数。
    pub ally_toughness_gain: f64,
    /// 队友单次攻击未削韧时获得的恶报层数。
    pub ally_hit_gain: Option<f64>,
    /// 启用本体的选招评分、选敌标记与终结技优先级。
    pub use_base_ai: bool,
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn apply(id: ModifierKey) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target: SelfUnit,
    }
}

fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SelfUnit,
    }
}

fn conditional(left: Expr, comparison: Comparison, threshold: f64, id: ModifierKey) -> Effect {
    Effect::Conditional {
        condition: Condition::Compare {
            left,
            comparison,
            right: n(threshold),
        },
        then_effects: vec![apply(id)],
        else_effects: vec![],
    }
}

fn hit(
    input: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    amount: f64,
    ignore_weakness: f64,
) -> Vec<Effect> {
    let mut effects = vec![attack_damage(
        Element::Quantum,
        target,
        attack_type,
        n(ratio),
    )];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element: Element::Quantum,
            ignore_weakness,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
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

fn actions(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    rules: &Rules,
) -> Result<Vec<Action>, String> {
    let ignore = rules.ignore_weakness;
    let basic_level = input.levels.basic + u8::from(input.eidolons >= 3);
    let basic = 0.4 + 0.1 * f64::from(basic_level);
    let mut normal = vec![];
    for weight in [0.4, 0.6] {
        normal.extend(hit(
            input,
            AbilityTarget,
            AttackType::Direct,
            basic * weight,
            10. * weight,
            ignore,
        ));
    }
    normal.push(Effect::AttackFinish);
    let skill = 0.7 + 0.07 * growth(input.levels.skill + 2 * u8::from(input.eidolons >= 3));
    let mut blast = hit(input, AbilityTarget, AttackType::Direct, skill, 20., ignore);
    blast.push(area(
        TargetArea::Splash,
        hit(
            input,
            ContextTarget,
            AttackType::Direct,
            skill / 2.,
            10.,
            ignore,
        ),
    ));
    blast.push(Effect::AttackFinish);

    // 自动战斗先检查战技的费用和选招评分，再尝试普攻。
    let skill_action = Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: blast,
    };
    if rules.use_base_ai {
        targeting::install(scene, input, &skill_action)?;
    }
    let mut actions = vec![
        skill_action,
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: normal,
        },
    ];
    if input.technique {
        actions.push(Action {
            id: TECHNIQUE.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects: vec![
                area(
                    TargetArea::All,
                    hit(input, ContextTarget, AttackType::Maze, 0.8, 20., ignore),
                ),
                Effect::AttackFinish,
            ],
        });
    }
    Ok(actions)
}

/// Skill03_AddAttackRatio 在 OnBeforeHit 预估全属性削韧。原表的 30 折合 10 韧性。
fn projected_loss() -> Expr {
    Expr::Minimum {
        left: Box::new(Expr::TargetToughness {
            target: AbilityTarget,
            ratio: false,
        }),
        right: Box::new(Expr::Multiply {
            left: Box::new(n(40.)),
            right: Box::new(Expr::Add {
                left: Box::new(n(1.)),
                right: Box::new(Expr::Attribute {
                    stat: Attribute::BreakEfficiency,
                    read: Read::Total,
                }),
            }),
        }),
    }
}

fn ultimate(input: &CharacterBuild, rules: &Rules, growth: f64) -> Action {
    let mut effects = vec![];
    if input.eidolons >= 4 {
        effects.push(apply(E4));
    }
    if input.traces.b2 {
        effects.push(conditional(
            Expr::TargetToughness {
                target: AbilityTarget,
                ratio: true,
            },
            Comparison::GreaterEqual,
            0.5,
            TRACE,
        ));
    }
    if input.break_damage.is_some() {
        effects.push(conditional(
            projected_loss(),
            Comparison::Greater,
            0.,
            BONUS,
        ));
    }
    let ratio = rules.ultimate_base + rules.ultimate_step * growth;
    effects.extend(hit(
        input,
        AbilityTarget,
        AttackType::Ultimate,
        ratio,
        40.,
        1.,
    ));
    effects.push(Effect::AttackFinish);
    effects.extend(rules.after_ultimate.iter().cloned());
    if input.traces.b2 {
        effects.push(remove(TRACE));
    }
    if input.break_damage.is_some() {
        effects.push(remove(BONUS));
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 120.,
        energy_gain: 5.,
        effects,
    }
}

/// 安装本体。天赋追击弹射三次，队友每次攻击削韧可提供一层恶报。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let rules = Rules {
        bounce_ratio: 0.45,
        finisher_ratio: None,
        follow_up_efficiency: 0.,
        follow_up_toughness: 5.,
        bounce_hits: 3,
        break_bonus: None,
        ignore_weakness: 0.,
        ultimate_base: 1.5,
        ultimate_step: 0.1,
        bonus_multiplier: 1.,
        after_ultimate: vec![],
        ally_toughness_gain: 1.,
        ally_hit_gain: None,
        use_base_ai: true,
    };
    install_with(scene, input, &rules)
}

/// 按形态登记常驻效果、动作和恶报监听，复活时重新应用常驻效果。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    rules: &Rules,
) -> Result<(), String> {
    let growth = growth(input.levels.ultimate + 2 * u8::from(input.eidolons >= 5));
    let mut register = |id: ModifierKey, property, value, turns: Option<u32>| {
        scene
            .register_modifier(
                id.name(),
                ModifierDefinition {
                    properties: vec![PropertyChange { property, value }],
                    lifetime: turns.map(|ticks| Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks,
                    }),
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                },
                None,
            )
            .map_err(|id| format!("conflicting Xueyi modifier {id:?}"))
    };
    let mut opening = vec![];
    if let Some(bonus) = rules.break_bonus {
        register(
            PASSIVE,
            Property::Bonus(Attribute::BreakEffect),
            n(bonus),
            None,
        )?;
        opening.push(apply(PASSIVE));
    }
    if input.traces.b1 {
        // 基础面板由 BreakDamage 提供，战斗增益从实时属性读取。
        let total = Expr::Add {
            left: Box::new(n(input.break_damage.map_or(0., |p| p.break_effect))),
            right: Box::new(Expr::Attribute {
                stat: Attribute::BreakEffect,
                read: Read::Basic,
            }),
        };
        register(
            CONVERSION,
            Property::Conversion {
                target: Attribute::DamageBonus,
                layer: Layer::Extra,
            },
            Expr::Minimum {
                left: Box::new(n(2.4)),
                right: Box::new(total),
            },
            None,
        )?;
        opening.push(apply(CONVERSION));
    }
    if input.eidolons >= 4 {
        register(E4, Property::Bonus(Attribute::BreakEffect), n(0.4), Some(2))?;
    }
    if input.traces.b2 {
        register(TRACE, Property::DamageBonus, n(0.1), None)?;
    }
    if input.break_damage.is_some() {
        let step = (0.09 + 0.006 * growth) * rules.bonus_multiplier;
        let units = Expr::Maximum {
            left: Box::new(n(1.)),
            right: Box::new(Expr::Divide {
                left: Box::new(projected_loss()),
                right: Box::new(n(10.)),
            }),
        };
        register(
            BONUS,
            Property::DamageBonus,
            Expr::Multiply {
                left: Box::new(n(step)),
                right: Box::new(Expr::Minimum {
                    left: Box::new(n(4.)),
                    right: Box::new(units),
                }),
            },
            None,
        )?;
    }
    let owner = scene.owner().to_owned();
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
    if !opening.is_empty() {
        scene.add_trigger(trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            opening.clone(),
        ));
    }
    if input.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECHNIQUE.into()),
                target: SelfUnit,
            }],
        );
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    let mut attacks = actions(scene, input, rules)?;
    attacks.push(ultimate(input, rules, growth));
    scene.set_actions(attacks);
    karma::install(scene, input, rules)
}
