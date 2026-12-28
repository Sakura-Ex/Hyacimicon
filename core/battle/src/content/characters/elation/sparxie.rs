//! 火花的技能、直播连线与欢愉增益。先用本体养成解析技能，再应用玩法参数并安装动作。

mod actions;
mod generated_bonuses;
mod generated_keys;
mod generated_skills;
mod passive;
mod stream;

use crate::{
    content::{
        characters::{attack_damage, attack_hit, attack_toughness, n},
        prelude::*,
    },
    elements::Element::Fire,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use generated_bonuses::*;
use generated_keys::*;
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

/// 火花在伤害结算和欢愉技弹射中使用的配置。互动次数与礼物池由各自的战斗实例保存。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct Sparxie {
    /// 本体星魂等级，用于判定额外回合与欢愉增益。
    pub(crate) rank: u8,
    back: bool,
    basic_borrow: f64,
    crit_per_point: f64,
    enhanced_passive: bool,
    bounce: f64,
    bounces: u8,
    bounce_stance: f64,
    break_damage: Option<BreakDamage>,
}

/// 装配中的技能参数和阵位规则，登记动作前可按玩法调整。
pub(crate) struct Kit {
    runtime: Sparxie,
    skills: generated_skills::Params,
    basic_points: f64,
    refund: f64,
}

impl Kit {
    /// 用当前角色的技能等级、星魂、行迹和队伍的升格规则构造本体技能。
    pub(crate) fn base(b: &CharacterBuild, team: &Team) -> Self {
        let skills = generated_skills::resolve(b);
        Self {
            runtime: Sparxie {
                rank: b.eidolons,
                back: false,
                basic_borrow: 0.,
                crit_per_point: if b.traces.b3 {
                    CRIT_DAMAGE_PER_PUNCHLINE
                } else {
                    0.
                },
                enhanced_passive: super::aha::enhanced_passive(team),
                bounce: skills.bounce,
                bounces: skills.bounces as u8,
                bounce_stance: skills.elation_stance[0] / 3.,
                break_damage: b.break_damage,
            },
            skills,
            basic_points: 0.,
            refund: 0.,
        }
    }

    /// 指定普攻借用的欢愉伤害比例，以及普攻发动前发放的笑点。
    pub(crate) fn borrow(&mut self, share: f64, points: f64) {
        self.runtime.basic_borrow = share;
        self.basic_points = points;
    }

    /// 改用后台的强化普攻、欢愉伤害、暴击伤害加成和结算返点。
    pub(crate) fn backstage(
        &mut self,
        [enhanced, increment]: [f64; 2],
        echo: f64,
        bounce: f64,
        crit_per_point: f64,
        refund: f64,
    ) {
        self.runtime.back = true;
        self.refund = refund;
        self.runtime.crit_per_point = crit_per_point;
        self.skills.enhanced = enhanced;
        self.skills.enhanced_splash = enhanced * 0.5;
        self.skills.increment = increment;
        self.skills.increment_splash = increment * 0.5;
        self.skills.echo = echo;
        self.skills.echo_splash = echo * 0.5;
        self.skills.echo_bounce = echo * 0.5;
        self.skills.area = bounce * 2.;
        self.runtime.bounce = bounce;
    }

    /// 在确认阵位后登记准备输入、可选动作、星魂监听和欢愉技出场顺序。
    pub(crate) fn install_with(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        scene.ensure_base_speed(107.);
        self.install_stream(scene)?;
        self.passives(scene, b)?;
        self.actions(scene, b, team)?;
        if !scene.register_elation_skill(ElationSkillRules {
            borrow: if self.runtime.basic_borrow > 0. {
                1.
            } else {
                0.
            },
            fixed_punchlines: 20.,
            ..Default::default()
        }) {
            return Err("duplicate Sparxie elation rules".into());
        }
        scene.register_sparxie(self.runtime)?;
        scene.register_performer(ELATION.name(), 144)
    }
}

/// 用本体参数安装直播、互动和欢愉技，玩法入口通过配置覆写星级收益。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Kit::base(b, team).install_with(scene, b, team)
}

fn apply(id: ModifierKey, target: Target, stacks: Expr) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks,
        target,
    }
}

fn has(id: ModifierKey) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target: SelfUnit,
    }
}

fn stacks(id: ModifierKey) -> Expr {
    Expr::ModifierStacks {
        id: id.into(),
        target: SelfUnit,
    }
}

fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}

fn grant(id: ModifierKey) -> Effect {
    apply(id, SelfUnit, n(1.))
}

fn conditional(
    condition: Condition,
    then_effects: Vec<Effect>,
    else_effects: Vec<Effect>,
) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn scale(value: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(factor).into(),
    }
}

fn capped(value: Expr, cap: f64) -> Expr {
    Expr::Minimum {
        left: value.into(),
        right: n(cap).into(),
    }
}

fn modifier(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    stack_mode: StackMode,
    max_stacks: u32,
    turns: Option<u32>,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                stack_mode,
                max_stacks,
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties,
            },
            None,
        )
        .map_err(|key| format!("duplicate modifier {key}"))
}
