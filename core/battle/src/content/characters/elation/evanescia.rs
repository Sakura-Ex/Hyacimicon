//! 绯英本体的技能成长、行迹和星魂。货币战争在登记动作前替换星级与阵位参数。
mod actions;
mod runtime;

use crate::{
    content::characters::{
        attack_damage, attack_hit, attack_toughness, n, skill_growth_steps as steps,
    },
    content::prelude::*,
    elements::Element::Physical,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

const BASIC: ActionKey = ActionKey::new("evanescia/basic");
const SKILL: ActionKey = ActionKey::new("evanescia/skill");
const ULT: ActionKey = ActionKey::new("evanescia/ultimate");
const FOX: ActionKey = ActionKey::new("evanescia/fox");
const ELATION: ActionKey = ActionKey::new("evanescia/elation");
const TALENT: ModifierKey = ModifierKey::new("evanescia/talent");
const EXPOSE: ModifierKey = ModifierKey::new("evanescia/expose");

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
/// 绯英本场使用的技能参数。能量、追击进度与临时倍率由各自的实例维护。
pub struct Evanescia {
    rank: u8,
    pub(crate) wars: bool,
    pub(crate) back: bool,
    pub(crate) share_gain: bool,
    pub(crate) share_expiry: bool,
    pub(crate) expose: bool,
    extra_hits: bool,
    basic: f64,
    pub(crate) skill: f64,
    pub(crate) punchlines: f64,
    pub(crate) ultimate: f64,
    pub(crate) bounce: f64,
    pub(crate) performance: f64,
    pub(crate) fox: f64,
    pub(crate) fox_energy: f64,
    pub(crate) fox_echo: f64,
    pub(crate) skill_echo: f64,
    pub(crate) ultimate_echo: f64,
    pub(crate) bounce_echo: f64,
    pub(crate) ignore: f64,
    pub(crate) boost: f64,
    pub(crate) bank_limit: f64,
    pub(crate) moon: f64,
    break_damage: Option<BreakDamage>,
}

impl Evanescia {
    /// 按养成等级计算本体技能倍率。三魂与五魂各提高一级欢愉技。
    pub(crate) fn base(b: &CharacterBuild, team: &Team) -> Self {
        let enhanced = super::aha::enhanced_passive(team);
        let levels = b.levels;
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let ult = steps(levels.ultimate + 2 * e3);
        let talent = 1. + 0.1 * steps(levels.talent + 2 * e5);
        Self {
            rank: b.eidolons,
            ignore: if enhanced { 0.24 } else { 0.1 },
            boost: if enhanced { 1.5 } else { 0.75 },
            bank_limit: if enhanced { 240. } else { 60. },
            share_gain: b.traces.b1,
            share_expiry: b.traces.b3,
            expose: b.traces.b2,
            extra_hits: b.traces.b1,
            basic: 0.5 + 0.1 * f64::from(levels.basic + e3 - 1),
            skill: 1.5 + 0.15 * steps(levels.skill + 2 * e5),
            punchlines: 10.,
            ultimate: 0.8 + 0.08 * ult,
            bounce: 0.72 + 0.048 * ult,
            performance: 0.55 + 0.055 * steps(levels.elation + e3 + e5),
            fox: 0.5 * talent,
            fox_energy: 10.,
            fox_echo: 0.125 * talent,
            skill_echo: 0.08 * talent,
            ultimate_echo: 0.12 * talent,
            bounce_echo: 0.14 * talent,
            break_damage: b.break_damage,
            ..Self::default()
        }
    }

    /// 按最终阵位与技能参数绑定本场资源。`previous` 为入场前累计的增伤层数。
    /// 重复安装或缺少阿哈时刻时返回错误，整队组装负责回滚。
    pub(crate) fn install_with(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        previous: u32,
    ) -> Result<(), String> {
        scene.check_evanescia()?;
        scene.ensure_base_speed(104.);
        runtime::bind(scene, previous)?;
        self.passives(scene)?;
        self.actions(scene, b);
        if !scene.register_elation_skill(ElationSkillRules {
            extra_banger_turns: u8::from(self.rank >= 6),
            borrow: if self.wars { 1. } else { 0. },
            fixed_punchlines: 20.,
            ..Default::default()
        }) {
            return Err("duplicate Evanescia elation rules".into());
        }
        scene.register_evanescia(self)?;
        scene.register_performer(ELATION.name(), 146)
    }

    fn passives(&self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        let mut properties = vec![PropertyChange {
            property: Property::conversion(Attribute::Elation),
            value: Expr::Multiply {
                left: Expr::attribute(Attribute::CritDamage).into(),
                right: n(0.2).into(),
            },
        }];
        for (active, stat, amount) in [
            (self.extra_hits && !self.back, Attribute::CritRate, 0.30),
            (self.rank >= 1, Attribute::ResistancePenetration, 0.20),
            (self.rank >= 2, Attribute::CritDamage, 0.36),
        ] {
            if active {
                properties.push(PropertyChange {
                    property: Property::Bonus(stat),
                    value: n(amount),
                });
            }
        }
        scene
            .register_modifier(
                TALENT.name(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties,
                },
                None,
            )
            .map_err(|key| format!("duplicate modifier {key}"))?;
        scene.add_opening(
            priority::EnterBattle::BeforeBattle,
            vec![apply(TALENT, Target::SelfUnit)],
        );
        if self.expose {
            scene
                .register_modifier(
                    EXPOSE.name(),
                    ModifierDefinition {
                        stack_mode: StackMode::ReplaceBySource,
                        max_stacks: 1,
                        lifetime: Some(Lifetime {
                            event: BattleEvent::TurnEnd,
                            unit: TickUnit::Owner,
                            ticks: 3,
                        }),
                        properties: vec![PropertyChange {
                            property: Property::Vulnerability,
                            value: n(0.12),
                        }],
                    },
                    None,
                )
                .map_err(|key| format!("duplicate modifier {key}"))?;
        }
        Ok(())
    }
}

fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

/// 为本体登记动作、行迹和参演编号，初始跨场增伤层数为零。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Evanescia::base(input, team).install_with(scene, input, 0)
}
