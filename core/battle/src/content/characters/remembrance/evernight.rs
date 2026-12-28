//! 长夜月与忆灵「长夜」共用一份安装参数。组队时先选定玩法形态，再登记忆质、状态与忆灵行为。

mod actions;
mod aura;
mod generated_bonuses;
mod generated_keys;
mod generated_properties;
mod generated_skills;
mod memoria;

use crate::{
    content::{
        characters::{
            n,
            support::{change, grant, has, revoke, when},
        },
        prelude::*,
    },
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use generated_bonuses as bonus;
use generated_keys::*;
use generated_skills::Params;
use Target::{
    AbilityTarget, ContextTarget, EventSource, EventTarget, MemospriteOwner, OwnedMemosprite,
    SelfUnit,
};

const NORMAL: ActionKey = ActionKey::new("evernight.evey.normal");
const BURST: ActionKey = ActionKey::new("evernight.evey.burst");
const EVEY: ModifierKey = ModifierKey::new("evernight.evey");
const SPRITE: ModifierKey = ModifierKey::new("evernight.sprite");
const READY: ModifierKey = ModifierKey::new("evernight.ready");
const AUTO: ModifierKey = ModifierKey::new("evernight.automatic");
const AURA: ModifierKey = ModifierKey::new("evernight.aura");
const HASTE: ModifierKey = ModifierKey::new("evernight.haste");
const POEM: ModifierKey = ModifierKey::new("evernight.poem");
const BLESSING: VariableKey = VariableKey::new(3, "evernight.poem_bonus");
const DAWN_BONUS: VariableKey = VariableKey::new(4, "evernight.dawn_bonus");
const PROGRESS: VariableKey = VariableKey::new(5, "evernight.progress");
const SPRITE_HP: VariableKey = VariableKey::new(6, "evernight.sprite_hp");
const COUNT: VariableKey = VariableKey::new(7, "evernight.count");
const NORMAL_STEPS: VariableKey = VariableKey::new(9, "evernight.normal_steps");

#[derive(Clone, Copy)]
/// 后台形态下长夜的速度倍率，以及每损失一点生命为前台提供的治疗量。
pub(crate) struct Back {
    /// 后台长夜的速度相对基础值的倍率。
    pub speed: f64,
    /// 长夜消耗生命时，按消耗量计算前台治疗的比例。
    pub healing: f64,
}

/// 从本体养成解析技能。货币战争在登记动作前按星级和羁绊调整参数。
pub(crate) struct Tuning {
    p: Params,
    back: Option<Back>,
    /// 召唤羁绊生效时单次获得的额外忆质。
    pub summon_gain: f64,
    /// 每次达到召唤羁绊治疗门槛时，从长夜生命上限取用的比例。
    pub summon_heal: f64,
}

impl Tuning {
    /// 读取当前角色和忆灵的技能等级。召唤羁绊由玩法入口另行指定。
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        Self {
            p: generated_skills::resolve(b),
            back: None,
            summon_gain: 0.,
            summon_heal: 0.,
        }
    }

    /// 将前台星级加成叠加到本体易伤。
    pub(crate) fn boost_vulnerability(&mut self, bonus: f64) {
        self.p.vulnerability += bonus;
    }

    /// 改用后台行动和治疗参数，并设置当前星级的强化忆灵技门槛与倍率。
    pub(crate) fn backstage(
        &mut self,
        back: Back,
        threshold: f64,
        normal: [f64; 3],
        burst: [f64; 4],
    ) {
        self.back = Some(back);
        self.p.threshold = threshold;
        [self.p.normal, self.p.normal_bonus, self.p.step] = normal;
        [
            self.p.burst,
            self.p.splash,
            self.p.damage_bonus,
            self.p.vulnerability,
        ] = burst;
    }

    /// 先把资源和监听绑定到主人及预留的忆灵实例，再安装二者的动作。安装失败由整队组装撤销。
    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        for key in [
            MEMORIA,
            SPENT,
            EXTRA_CRIT,
            BLESSING,
            DAWN_BONUS,
            PROGRESS,
            SPRITE_HP,
            COUNT,
            memoria::BEFORE_COST,
            NORMAL_STEPS,
        ] {
            scene.set_variable(key, 0.)?;
        }
        scene.ensure_base_speed(99.);
        let sprite = scene.next_memosprite_id();
        if self.back.is_none() {
            for (&owner, &base) in team.base_ids() {
                if base == super::cyrene::BASE_ID {
                    let demiurge = scene.memosprite_id(owner);
                    for (event, subject) in [
                        (BattleEvent::Death, owner),
                        (BattleEvent::MemospriteExit, demiurge),
                        (BattleEvent::Revive, scene.owner()),
                    ] {
                        listen(scene, event, Some(subject), None, blessing(SelfUnit, 0.));
                    }
                }
            }
        }
        aura::install(scene, b, &self, sprite)?;
        memoria::install(scene, b, &self, sprite);
        actions::install(scene, b, team, &self, sprite)
    }
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Tuning::base(b).install(scene, b, team)
}

/// 按昔涟提供的祝福倍率写入接收者的专属加成。
pub(crate) fn blessing(target: Target, scale: f64) -> Vec<Effect> {
    [(EXTRA_CRIT, 0.06), (BLESSING, 0.09)]
        .into_iter()
        .map(|(key, value)| Effect::SetDynamicValue {
            target,
            key: key.into(),
            value: n(value * scale),
        })
        .collect()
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

fn floor_ratio(value: Expr, divisor: f64) -> Expr {
    Expr::Floor {
        value: Expr::Divide {
            left: value.into(),
            right: n(divisor).into(),
        }
        .into(),
    }
}

fn hp(target: Target) -> Expr {
    Expr::TargetHealth {
        target,
        field: TargetHealthField::MaxHp,
    }
}

fn at_least(left: Expr, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison: Comparison::GreaterEqual,
        right: n(value),
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn each(side: TargetSide, area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(side)
        },
        effects,
    }
}

fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    action: Option<ActionKey>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        subject: subject.map(Into::into),
        action: action.map(Into::into),
        ..Trigger::new(scene.owner(), event, effects)
    });
}
