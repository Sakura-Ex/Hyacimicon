//! 货币战争 S2 星期日（131302），依据 4.8.0 的 GridFightRoleStar 和后台事件 62528。
//!
//! 前台沿用本体战技，后台按星级替换战技和天赋。两排的蒙福都给选定角色和
//! 已在场的召唤物加速，另为整个小队提供暴伤。后入场的忆灵只补领小队暴伤。
//!
//! 后台光锥 [`LightConeId::A_GROUNDED_ASCENT`](crate::content::prelude::LightConeId::A_GROUNDED_ASCENT)
//! 的独立增幅由传入的有效面板承接，角色安装时保留该值。

use crate::{
    content::characters::{
        harmony::sunday::{
            install_buffs, install_with, skill_effects, targeting, ultimate_effects, JUST_ADVANCED,
            LINK, SKILL, TEAM_CRIT,
        },
        n,
    },
    content::prelude::*,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

/// 后台自动战技不消耗战技点。
const BACK_SKILL: ActionKey = ActionKey::new("sunday.back.skill");
/// 后台终结技自带保底回能。
const BACK_ULTIMATE: ActionKey = ActionKey::new("sunday.back.ultimate");

/// 每次授予时读取星期日的暴伤基础区，避免重复转化。蒙福计时与清理由本体维护。
fn install_aura(scene: &mut CharacterSetup<'_>, ratio: f64, flat: f64) -> Result<(), String> {
    let bonus = PropertyChange {
        property: Property::Snapshot {
            target: Attribute::CritDamage,
            layer: Layer::Extra,
        },
        value: Expr::Add {
            left: Expr::Multiply {
                left: Expr::Attribute {
                    stat: Attribute::CritDamage,
                    read: Read::Basic,
                }
                .into(),
                right: n(ratio).into(),
            }
            .into(),
            right: n(flat).into(),
        },
    };
    scene.register_modifier(
        TEAM_CRIT.name(),
        ModifierDefinition {
            // 在场忆灵和新入场忆灵分别直接领取，排除从主人再次继承。
            properties: vec![
                bonus,
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: n(1.),
                },
            ],
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
        },
        None,
    )?;
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::MemospriteEnter,
        vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: LINK.into(),
                target: Target::SelfUnit,
            },
            then_effects: vec![Effect::AddModifier {
                id: TEAM_CRIT.into(),
                target: Target::EventTarget,
                stacks: n(1.),
            }],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 蒙福加分后再降低刚被拉条者的分数。
/// 进入自然回合或行动值被推回正数时解除降权。
fn avoid_just_advanced(scene: &mut CharacterSetup<'_>, skill: ActionKey) -> Result<(), String> {
    scene.register_modifier(
        JUST_ADVANCED.name(),
        ModifierDefinition {
            properties: vec![PropertyChange {
                property: Property::RemoveOnDelay,
                value: n(1.),
            }],
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnStart,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
        },
        None,
    )?;
    scene.ally_score_modifier(skill, JUST_ADVANCED, 0., 0.000010000076);
    Ok(())
}

/// 后台事件按战技首个参数缩放速度，战技回能取终结技第六个参数。
/// 三魂与五魂各给全队增加 3% 独立增幅，四魂在本人回合开始时回能。
fn install_back(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    i: usize,
    blessing: (f64, f64, f64),
) -> Result<(), String> {
    scene.set_automatic();
    scene.scale_speed([1., 1.25, 1.5, 1.75][i]);
    let bonus = 0.03 * f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
    scene.add_team_multiplier(bonus, bonus);
    let skill = (
        [0.15, 0.2, 0.25, 0.3][i],
        [0.3, 0.45, 0.6, 0.75][i],
        [0.5, 0.75, 1., 1.25][i],
    );
    install_buffs(scene, b, Some(blessing), Some(skill))?;
    let owner = scene.owner().to_owned();
    scene.add_trigger(Trigger {
        subject: Some(owner.clone()),
        ..Trigger::new(
            &owner,
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        )
    });
    if b.eidolons >= 4 {
        scene.add_trigger(Trigger {
            subject: Some(owner.clone()),
            ..Trigger::new(
                owner,
                BattleEvent::TurnStart,
                vec![Effect::RegenerateEnergy {
                    amount: n(8.),
                    target: Target::SelfUnit,
                }],
            )
        });
    }
    scene.set_actions(vec![
        Action {
            id: BACK_SKILL.into(),
            kind: ActionKind::Skill,
            energy_cost: 0.,
            energy_gain: 30.,
            sp_cost: 0,
            sp_gain: 0,
            effects: skill_effects(b, true, team, true),
        },
        Action {
            id: BACK_ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            energy_cost: 130.,
            energy_gain: 5.,
            sp_cost: 0,
            sp_gain: 0,
            effects: ultimate_effects(b, true, true),
        },
    ]);
    // 携带评分的选友表同时限定前台，保留输出权重、蒙福加分和刚拉条降权。
    let weights = targeting(scene, team, BACK_SKILL, BACK_ULTIMATE, true)?;
    scene.set_ally_target(BACK_SKILL.name(), Some(weights.clone()));
    scene.set_ally_target(BACK_ULTIMATE.name(), Some(weights));
    scene.set_auto_ultimate_priority(priority::AutoUltimate::AddSp);
    Ok(())
}

/// 安装前后台共用的强度、基础连击率和蒙福参数。初始能量由注册表和组装输入确定。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (power, combo, blessing) = match b.stars {
        1 => (125., 0.15, (0.20, 0.24, 0.12)),
        2 => (200., 0.20, (0.26, 0.30, 0.16)),
        3 => (275., 0.30, (0.32, 0.36, 0.20)),
        4 => (350., 0.40, (0.38, 0.42, 0.24)),
        _ => return Err("Sunday requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), Some(power), 0., 0.)?;
    scene.set_value(CURRENCY_WARS_BASE_COMBO_RATE.into(), combo);
    // 队友完成自身组装后再补速度白值。已登记忆灵保留显式白值，之后登记的
    // 忆灵由引擎在施加蒙福时从对应模板读取速度。
    scene.prepare_ally_speeds();
    scene.prepare_memosprite_speeds();
    install_aura(scene, blessing.1, blessing.2)?;
    if scene.row() == BattleRow::Back {
        install_back(scene, b, team, usize::from(b.stars - 1), blessing)?;
        avoid_just_advanced(scene, BACK_SKILL)
    } else {
        install_with(scene, b, team, Some(blessing))?;
        avoid_just_advanced(scene, SKILL)
    }
}
