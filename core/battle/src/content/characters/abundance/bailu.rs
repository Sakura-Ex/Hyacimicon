//! 白露本体与 S2 前后台共用治疗。依据 4.8.0 1d1c113d0 的 AvatarSkillConfig 121101–07、
//! AvatarRankConfig、AvatarSkillTreeConfig、Avatar_Bailu_00_Ability 和 ComplexSkillAI。
use super::healing;
use crate::{
    content::characters::{attack_hit, n, set, var},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("bailu.basic");
const SKILL: ActionKey = ActionKey::new("bailu.skill");
const ULTIMATE: ActionKey = ActionKey::new("bailu.ultimate");
const SAVES: VariableKey = VariableKey::new(0, "bailu.rescues");
const MARK: ModifierKey = ModifierKey::new("bailu.invigoration");
const HP: ModifierKey = ModifierKey::new("bailu.max_hp");
const HEALING: ModifierKey = ModifierKey::new("bailu.healing");
const DAMAGE: ModifierKey = ModifierKey::new("bailu.damage");

/// 以施放者最大生命乘倍率，再加固定值。生息在施加时求值。
pub(crate) fn healing_base((ratio, flat): (f64, f64)) -> Expr {
    Expr::Add {
        left: Expr::Multiply {
            left: Expr::MaxHp.into(),
            right: n(ratio).into(),
        }
        .into(),
        right: n(flat).into(),
    }
}

/// 登记持有者两回合的可驱散增益。叠层增益每次刷新寿命，生息续期保留次数。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    stack_mode: StackMode,
    max_stacks: u32,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                stack_mode,
                max_stacks,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
            },
            Some(StatusRule {
                kind: StatusKind::Buff,
                dispellable: true,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Bailu modifier {id}"))
}

/// 向指定目标施加一层增益。
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 四魂按战技每段实际落点叠加两回合增伤，重复命中同一人最多叠三层。
pub(crate) fn rank_four(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
) -> Result<Option<ModifierKey>, String> {
    if b.eidolons < 4 {
        return Ok(None);
    }
    define(
        scene,
        DAMAGE,
        vec![PropertyChange {
            property: Property::DamageBonus,
            value: n(0.1),
        }],
        StackMode::AddBySource,
        3,
    )?;
    Ok(Some(DAMAGE))
}

/// 第一段命中指定友方，随后两次独立抽取前台友方，允许重复。每跳按上一段等比衰减。
/// 每段治疗完成后，在同一目标上施加四魂增益。
pub(crate) fn bounce(base: (f64, f64), decay: f64, after: Option<ModifierKey>) -> Vec<Effect> {
    let segment = |target, factor: f64| {
        let mut effects = vec![Effect::Heal {
            target,
            scale: Scale::MaxHp,
            ratio: base.0 * factor,
            flat: base.1 * factor,
        }];
        if let Some(key) = after {
            effects.push(apply(key, target));
        }
        effects
    };
    let random = |factor| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            order: TargetOrder::Random,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: segment(ContextTarget, factor),
    };
    let retained = 1. - decay;
    let mut effects = segment(AbilityTarget, 1.);
    effects.extend([random(retained), random(retained * retained)]);
    effects
}

/// 在本人自救和遐蝶全局救援之间拦截前台队友的致命伤。共用全场次数，先扣次数再驱散和治疗。
pub(crate) fn rescue(
    scene: &mut CharacterSetup<'_>,
    uses: u32,
    (ratio, flat): (f64, f64),
) -> Result<(), String> {
    scene.set_variable(SAVES, f64::from(uses))?;
    let condition = Condition::All {
        conditions: vec![
            Condition::CanRescue,
            Condition::EventTargetInTeam,
            Condition::EventTargetIsCharacter,
            Condition::EventTargetOnRow {
                row: BattleRow::Front,
            },
            Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::HpConsumption,
                }
                .into(),
            },
            Condition::Compare {
                left: var(SAVES.name()),
                comparison: Comparison::Greater,
                right: n(0.),
            },
        ],
    };
    let spend = set(
        SAVES.name(),
        Expr::Subtract {
            left: var(SAVES.name()).into(),
            right: n(1.).into(),
        },
    );
    scene.add_trigger_at(
        priority::FatalRescue::AllyRescue as i32,
        Trigger::new(
            scene.owner(),
            BattleEvent::BeforeIncapacitation,
            vec![Effect::Conditional {
                condition,
                then_effects: vec![spend, Effect::PreventDeathByHealer { ratio, flat }],
                else_effects: vec![],
            }],
        ),
    );
    Ok(())
}

/// 大行迹「岐黄精义」按每段实际溢出量判断，包含生息快照和致命救援。
fn overheal(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    define(
        scene,
        HP,
        vec![PropertyChange {
            property: Property::MaxHpRatio,
            value: n(0.1),
        }],
        StackMode::ReplaceBySource,
        1,
    )?;
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::Heal,
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expr::Event {
                        field: EventValue::Overhealing,
                    },
                    comparison: Comparison::Greater,
                    right: n(0.),
                },
                then_effects: vec![apply(HP, EventTarget)],
                else_effects: vec![],
            }],
        )
    });
    Ok(())
}

/// 秘技和终结技共用生息。减伤与最后一次受击治疗同时结束，一魂在状态移除后检查满血。
fn talent(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let level = b.levels.talent + 2 * u8::from(b.eidolons >= 3);
    let mut properties = vec![PropertyChange {
        property: Property::LimitedHealingOnHit {
            hits: 2 + u8::from(b.traces.b2),
            full_hp_energy: if b.eidolons >= 1 { 8 } else { 0 },
        },
        value: healing_base(healing(level, 36.)),
    }];
    if b.traces.b3 {
        properties.push(PropertyChange {
            property: Property::DamageReduction,
            value: n(0.1),
        });
    }
    define(scene, MARK, properties, StackMode::ExtendBySource, 1)?;
    if b.traces.b1 {
        overheal(scene)?;
    }
    if b.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![apply(MARK, AllAllies)],
        );
    }
    rescue(scene, 1 + u32::from(b.eidolons >= 6), healing(level, 120.))
}

/// 雷属性单体普攻，五魂提高一级。
fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 5);
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects: attack_hit(
            Element::Thunder,
            AbilityTarget,
            AttackType::Direct,
            n(0.4 + f64::from(level) * 0.1),
            10.,
            b.break_damage,
        ),
    }
}

/// 战技沿用 Base_Natasha_SingleHeal 曲线，与白露自己的单攻评分比较。
fn skill(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let level = b.levels.skill + 2 * u8::from(b.eidolons >= 3);
    scene.set_ally_target(SKILL.name(), None);
    scene.auto_heal(
        SKILL,
        AutoHeal::CompareAttack {
            curve: vec![(0., 150.), (0.4, 110.), (0.6, 80.), (0.7, 0.), (1., 0.)],
            attack: BASIC.into(),
        },
    );
    Ok(Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: bounce(healing(level, 78.), 0.15, rank_four(scene, b)?),
    })
}

/// 先群疗，再逐人施加或延长生息，最后获得二魂治疗加成。
fn ultimate(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let level = b.levels.ultimate + 2 * u8::from(b.eidolons >= 5);
    let (ratio, flat) = healing(level, 90.);
    let mut effects = vec![
        Effect::Heal {
            target: AllAllies,
            scale: Scale::MaxHp,
            ratio,
            flat,
        },
        apply(MARK, AllAllies),
    ];
    if b.eidolons >= 2 {
        define(
            scene,
            HEALING,
            vec![PropertyChange {
                property: Property::Bonus(Attribute::HealingBonus),
                value: n(0.15),
            }],
            StackMode::ReplaceBySource,
            1,
        )?;
        effects.push(apply(HEALING, SelfUnit));
    }
    scene.auto_heal(ULTIMATE, AutoHeal::AtMost(0.5));
    Ok(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 100.,
        energy_gain: 5.,
        effects,
    })
}

/// 安装白露本体与 S2 前台的动作、天赋和自动选招。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    talent(scene, b)?;
    scene.prefer_common_attack(BASIC, Element::Thunder, [60, 40], false);
    let actions = vec![skill(scene, b)?, basic(b), ultimate(scene, b)?];
    scene.set_actions(actions);
    Ok(())
}
