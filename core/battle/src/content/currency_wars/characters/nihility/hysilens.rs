//! 海瑟音（141002）在货币战争 S2 的前后台技能与众声归海。
//!
//! 依据 4.8.0 的 GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、
//! GridFightBackRoleRank 和 Harscyline 的 S2 技能脚本。星级决定前后台强度、
//! 结界成长及后台技能倍率。前台技能等级和行迹沿用本体。
//!
//! 组装时由 [TeamBuild::hysilens_ultimates] 提供入战前的累计终结技次数，
//! [TeamBuild::hysilens_chimera_stars] 提供本场生效的 503 号奇美拉星级，缺省均为零。
//! 战后从 `hysilens.ultimates` 读取包含初值的累计次数。

use crate::{
    content::characters::{
        n,
        nihility::hysilens::{self as base, Rates},
        set,
        support::*,
        var,
    },
    content::prelude::*,
    expression::Expression as Expr,
    modifiers::{Lifetime, ModifierDefinition, Property, StackMode, TickUnit},
};

/// 本局累计施放次数，对应玩法属性 102。按次数存储，升星后按新星级重新计算。
const ULTIMATES: VariableKey = VariableKey::new(2, "hysilens.ultimates");
/// 后台天赋给予海瑟音本人的常驻增伤。
const PASSIVE: ModifierKey = ModifierKey::new("hysilens.back.passive");
/// 后台二魂给予其余队员的结界增伤。
const SHARE: ModifierKey = ModifierKey::new("hysilens.back.share");

/// 恢复入战前的累计次数，登记本人终结技结算后的成长。返回每笔结界伤害的额外倍率。
///
/// 终结技引爆使用施放前的层数，动作结束后再增加一层。奇美拉 503 的专属回能
/// 按终结技次数结算。队伍初始能量由提供入战面板的一方统一计算。
fn install_growth(
    scene: &mut CharacterSetup<'_>,
    stars: u8,
    team: &TeamBuild,
) -> Result<Expr, String> {
    let refund = match team.hysilens_chimera_stars {
        0 => 0.,
        1 => 5.,
        2 => 10.,
        3 => 20.,
        _ => return Err("Hysilens chimera 503 requires 0 to 3 stars".into()),
    };
    scene.set_variable(ULTIMATES, f64::from(team.hysilens_ultimates))?;
    let count = var(ULTIMATES.name());
    let next = Expr::Add {
        left: count.clone().into(),
        right: n(1.).into(),
    };
    let mut effects = vec![set(ULTIMATES.name(), next)];
    if refund > 0. {
        effects.push(Effect::Energy {
            target: Target::SelfUnit,
            amount: refund,
        });
    }
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            "",
            BattleEvent::ActionEnd,
            vec![when(
                Condition::ActionKind {
                    kind: ActionKind::Ultimate,
                },
                effects,
            )],
        )
    });
    Ok(Expr::Multiply {
        left: count.into(),
        right: n(0.04 * f64::from(stars)).into(),
    })
}

/// 以固定的 90% 增伤替换前台行迹的效果命中换算。二魂在结界退场时同步撤销。
fn back_bonuses(scene: &mut CharacterSetup<'_>, share: bool) -> Result<(), String> {
    let bonus = |lifetime| ModifierDefinition {
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        properties: vec![change(Property::DamageBonus, 0.9)],
        lifetime,
    };
    scene.register_modifier(PASSIVE.name(), bonus(None), None)?;
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![grant(PASSIVE, Target::SelfUnit)],
    );
    if !share {
        return Ok(());
    }
    scene.register_modifier(
        SHARE.name(),
        bonus(Some(Lifetime {
            event: BattleEvent::Death,
            unit: TickUnit::Source,
            ticks: 1,
        })),
        None,
    )?;
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        scene.add_trigger(Trigger::new(
            "",
            event,
            vec![when(has(base::ZONE, Target::SelfUnit), share_bonus())],
        ));
    }
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            "",
            BattleEvent::TurnStart,
            vec![when(
                Condition::Not {
                    condition: has(base::ZONE, Target::SelfUnit).into(),
                },
                vec![revoke(SHARE)],
            )],
        )
    });
    Ok(())
}

/// 二魂覆盖前后台、暂时不可选的队员和忆灵。移除本人名下的分享效果，保留常驻天赋。
fn share_bonus() -> Vec<Effect> {
    vec![
        grant(SHARE, Target::TeamAuraRecipients),
        Effect::RemoveModifier {
            id: SHARE.into(),
            target: Target::SelfUnit,
            from_any_source: false,
        },
    ]
}
/// 后台战技在易伤判定前回复常规能量。终结技展开结界时同步二魂，引爆后恢复战技点。
fn back_actions(scene: &mut CharacterSetup<'_>, share: bool) {
    let mut actions = scene.unit().actions.clone();
    for action in &mut actions {
        match action.kind {
            ActionKind::Skill => {
                action.effects.insert(
                    0,
                    Effect::RegenerateEnergy {
                        amount: n(action.energy_gain),
                        target: Target::SelfUnit,
                    },
                );
                action.energy_gain = 0.;
            }
            ActionKind::Ultimate => {
                if share {
                    action.effects.splice(0..0, share_bonus());
                }
                action.effects.push(Effect::SkillPoints { amount: n(1.) });
            }
            _ => {}
        }
    }
    scene.set_actions(actions);
}

/// 按星级安装强度、众声归海与前后台技能。前台沿用本体养成，后台按星级取固定倍率。
/// 后台三魂、五魂各给本人增加 8% 独立伤害增幅。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let strength = [125., 200., 275., 350.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1.25, 0.)?;
    let extra = install_growth(scene, input.stars, &team.input)?;
    if scene.row() == BattleRow::Front {
        return base::install_kit(scene, input, Rates::new(input), Some(extra), 1., false);
    }
    scene.set_automatic();
    scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
    let rates = Rates {
        basic: 0.,
        skill: [1.8, 2.25, 3.24, 5.04][i],
        vulnerability: [0.15, 0.2, 0.25, 0.3][i],
        ultimate: [2.5, 3.125, 4.5, 7.][i],
        defense: 0.25,
        zone: [0.8, 1., 1.44, 2.24][i],
        dot: 0.25,
        detonation: [1.5, 1.8, 2.1, 2.4][i],
    };
    let mut back = input.clone();
    back.technique = false;
    back.technique_uses = 0;
    back.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    let share = input.eidolons >= 2;
    back_bonuses(scene, share)?;
    base::install_kit(scene, &back, rates, Some(extra), 1., true)?;
    back_actions(scene, share);
    Ok(())
}
