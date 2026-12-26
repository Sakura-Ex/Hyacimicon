//! 知更鸟·晴歌（1512）的动作、气氛与晴空乐手。整队安装时登记一个忆灵和独立的 Fever 计时条。
//!
//! 贝茜、啾米、派丁共用生命与行动条，成员数控制易伤和登台时机。特邀嘉宾按主人识别攻击来源。
//! 本体参数对应 4.8.0（1d1c113d0）的 AvatarSkillConfig、AvatarRankConfig 和 RobinS、RobinSServant 能力。
mod actions;
mod aura;
mod fever;

use crate::{
    content::{
        characters::{n, skill_growth_steps as growth},
        prelude::*,
    },
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, ContextTarget, EventSource, EventTarget, MemospriteOwner, OwnedMemosprite,
    SelfUnit, TeamAuraRecipients,
};

const BASIC: ActionKey = ActionKey::new("robin_sp.basic");
const SKILL: ActionKey = ActionKey::new("robin_sp.skill");
const ULTIMATE: ActionKey = ActionKey::new("robin_sp.ultimate");
const BAND: ActionKey = ActionKey::new("robin_sp.band");
const TIMER: TimerKey = TimerKey::new("robin_sp.remaining_av");

const MOOD: VariableKey = VariableKey::new(0, "robin_sp.atmosphere");
const MEMBERS: VariableKey = VariableKey::new(1, "robin_sp.members");
const RECORD: VariableKey = VariableKey::new(2, "robin_sp.record");
const OVERFLOW: VariableKey = VariableKey::new(3, "robin_sp.overflow");
const RHYTHM: VariableKey = VariableKey::new(4, "robin_sp.rhythm");
const ENTERED: VariableKey = VariableKey::new(5, "robin_sp.entered");
const AI_LOCK: ModifierKey = ModifierKey::new("robin_sp.ai_lock");
const GUEST: ModifierKey = ModifierKey::new("robin_sp.guest");
const FEVER: ModifierKey = ModifierKey::new("robin_sp.fever");
const WAIT: ModifierKey = ModifierKey::new("robin_sp.wait");
const PLAY: ModifierKey = ModifierKey::new("robin_sp.play");
const SUPPORT: ModifierKey = ModifierKey::new("robin_sp.support");
const CHARGED: ModifierKey = ModifierKey::new("robin_sp.charged");
const ENCORE: ModifierKey = ModifierKey::new("robin_sp.encore");
const USING: ModifierKey = ModifierKey::new("robin_sp.using");
const MUSICIAN: ModifierKey = ModifierKey::new("robin_sp.musician");

/// 一场战斗的固定倍率。速度使用面板点数，治疗和回能分别按乐手生命上限与受益者能量上限取比例。
pub(crate) struct Tuning {
    pub back: bool,
    pub wars: bool,
    pub healing: f64,
    pub energy: f64,
    pub ignore: [f64; 2],
    pub damage: f64,
    pub bonus: [f64; 2],
    pub vulnerability: f64,
    pub chord: [f64; 4],
    pub per_unit: f64,
    pub per_summon: f64,
    pub sprite_speed: f64,
}

impl Tuning {
    pub(crate) fn base(b: &CharacterBuild, speed: f64) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let talent = f64::from(4 + b.levels.memosprite_talent + e3);
        Self {
            back: false,
            wars: false,
            healing: 0.5 + 0.05 * growth(b.levels.skill + 2 * e3),
            energy: 0.12 + 0.008 * growth(b.levels.ultimate + 2 * e5),
            ignore: [0.1 + 0.005 * growth(b.levels.talent + 2 * e3), 0.005],
            damage: 0.15 * f64::from(4 + b.levels.memosprite_skill + e5),
            bonus: [0.06 * talent, 0.002 * talent],
            vulnerability: 0.008 * talent,
            chord: [0.16, 0.004, 0.4, 0.015],
            per_unit: 0.,
            per_summon: 0.,
            sprite_speed: speed * 1.8,
        }
    }

    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        for key in [MOOD, MEMBERS, RECORD, OVERFLOW, RHYTHM, ENTERED] {
            scene.set_variable(key, 0.)?;
        }
        let sprite = scene.next_memosprite_id();
        aura::install(scene, b, team, &self)?;
        fever::install(scene, b, &self, sprite);
        actions::install(scene, b, team, &self, sprite)
    }
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Tuning::base(b, scene.unit().stats.speed).install(scene, b, team)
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
fn min(left: Expr, right: Expr) -> Expr {
    Expr::Minimum {
        left: left.into(),
        right: right.into(),
    }
}
fn linear([base, rate]: [f64; 2]) -> Expr {
    add(n(base), mul(MOOD.read(), n(rate)))
}
fn compare(left: Expr, comparison: Comparison, right: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}
fn at_least(key: VariableKey, value: f64) -> Condition {
    compare(key.read(), Comparison::GreaterEqual, n(value))
}
fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn grant(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn revoke(id: ModifierKey) -> Effect {
    Effect::RevokeModifier { id: id.into() }
}
fn branch(condition: Condition, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}
fn when(condition: Condition, effects: Vec<Effect>) -> Effect {
    branch(condition, effects, vec![])
}
fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        subject: subject.map(Into::into),
        ..Trigger::new(scene.owner(), event, effects)
    });
}
