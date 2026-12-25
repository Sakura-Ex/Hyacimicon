//! 赛飞儿（1406）。4.8 快照 1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Cipher_00_Ability。老主顾、记账与技能分开安装，
//! 货币战争后台由 BattleEvent_GridFight_S2_Cipher_00_Ability 提供替换参数。
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllEnemies, ContextTarget, EnemyAuraRecipients, EventTarget, SelfUnit,
};

mod actions;
mod ledger;
mod patron;

const BASIC: ActionKey = ActionKey::new("cipher.basic");
const SKILL: ActionKey = ActionKey::new("cipher.skill");
const ULTIMATE: ActionKey = ActionKey::new("cipher.ultimate");
const FOLLOW: ActionKey = ActionKey::new("cipher.follow_up");
/// 唯一的老主顾标记。昔涟的专属祝福按此标记区分减防档位。
pub(crate) const PATRON: ModifierKey = ModifierKey::new("cipher/patron");
const AURA: ModifierKey = ModifierKey::new("cipher/aura");
const WEAK: ModifierKey = ModifierKey::new("cipher/weak");
const ATK: ModifierKey = ModifierKey::new("cipher/attack");
const E1: ModifierKey = ModifierKey::new("cipher/follow_attack");
const E2: ModifierKey = ModifierKey::new("cipher/vulnerability");
const PASSIVE: ModifierKey = ModifierKey::new("cipher/passive");

/// 跨波次保留的实际记录值。真伤结算读取此值，清账前包含终结技自己的量子伤害。
const RECORD: VariableKey = VariableKey::new(0, "cipher/record");
const USED: VariableKey = VariableKey::new(1, "cipher/follow_used");
const COUNT: VariableKey = VariableKey::new(2, "cipher/targets");
const SHARE: VariableKey = VariableKey::new(3, "cipher/share");
const RATE: VariableKey = VariableKey::new(4, "cipher/rate");
const PENDING: VariableKey = VariableKey::new(5, "cipher/pending");

/// 动作使用攻击力倍率，记账和易伤使用小数比例。
pub(crate) struct Kit {
    /// 战技主目标倍率，后台作用于全体。
    pub skill: f64,
    /// 虚弱降低敌人伤害的比例。
    pub weaken: f64,
    /// 后台虚弱附带的易伤。
    pub skill_vulnerability: f64,
    /// 战技提供的攻击力加成。
    pub atk_buff: f64,
    /// 终结技首段单体倍率。
    pub ultimate: f64,
    /// 终结技末段扩散或全体倍率。
    pub blast: f64,
    /// 一次完整追击的倍率。
    pub follow: f64,
    /// 在场时提供的敌方全体易伤。
    pub vulnerability: f64,
    /// 我方对老主顾的记账比例。
    pub main_ratio: f64,
    /// 我方对其他敌人的记账比例。
    pub other_ratio: f64,
    /// 玩法提供的额外记账比例，每次命中时重新求值。
    pub extra_record: Option<Expr>,
    /// 后台使用群攻战技、追击和终结技尾段。
    pub back: bool,
}

impl Kit {
    /// 三魂提高普攻和终结技等级，五魂提高战技和天赋等级。
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let e5 = 2 * u8::from(b.eidolons >= 5);
        let ult = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
        Self {
            skill: 1. + 0.1 * growth(b.levels.skill + e5),
            weaken: 0.1,
            skill_vulnerability: 0.,
            atk_buff: 0.3,
            ultimate: 0.6 + 0.06 * ult,
            blast: 0.2 + 0.02 * ult,
            follow: 0.75 + 0.075 * growth(b.levels.talent + e5),
            vulnerability: if b.traces.b3 { 0.4 } else { 0. },
            main_ratio: 0.12,
            other_ratio: if b.traces.b2 { 0.08 } else { 0. },
            extra_record: None,
            back: false,
        }
    }

    /// 每位赛飞儿独立持有账本和追击额度。注册完状态后再按事件安装监听。
    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        _team: &Team,
    ) -> Result<(), String> {
        for key in [RECORD, USED, COUNT, SHARE, RATE, PENDING] {
            scene.set_variable(key, 0.)?;
        }
        patron::install(scene, b, &self)?;
        ledger::install(scene, b, &self);
        actions::install(scene, b, &self)
    }
}

/// 安装本体。普通战斗与货币战争前台共用动作和天赋。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Kit::base(b).install(scene, b, team)
}

/// 同一来源刷新持续时间。只有需要效果命中判定的负面状态传入基础概率。
fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    props: &[(Property, f64)],
    ticks: Option<u32>,
    chance: Option<f64>,
) -> Result<(), String> {
    let status = chance.map(|p| StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: Some(Chance::Base(p)),
    });
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: ticks.map(|ticks| Lifetime {
                    ticks,
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                }),
                properties: props
                    .iter()
                    .map(|&(property, v)| PropertyChange {
                        property,
                        value: n(v),
                    })
                    .collect(),
            },
            status,
        )
        .map_err(|name| format!("duplicate Cipher modifier {name}"))
}

/// 监听本人的事件或所有单位的同类事件。
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let mut trigger = Trigger::new(scene.owner(), event, effects);
    if own {
        trigger.subject = Some(scene.owner().into());
    }
    scene.add_trigger(trigger);
}

fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn compare(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
    }
}

fn read(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}

fn set(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn mul(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}

fn enemies(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}
