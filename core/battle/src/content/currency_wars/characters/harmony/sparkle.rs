//! 货币战争 S2 前台花火（130602）。
//!
//! 4.8.0 的 GridFightRoleStar 仅替换强化本体的终结技。沿用本体恢复战技点、
//! 记录溢出和施加谜诡的顺序，在六魂扩散前按星级施加谜语并结算笑点。

use crate::{
    content::characters::{
        harmony::sparkle::{define, install_with},
        support::{change, grant, has, revoke, when},
    },
    content::currency_wars::height,
    content::prelude::*,
    modifiers::Property,
};

/// 谜语由花火持有，重复施放刷新三回合的持续时间。
const RIDDLE: ModifierKey = ModifierKey::new("sparkle.riddle");
/// 谜语在敌人身上的易伤。与本体幻相分别结算，共用花火的谜语计时。
const VULNERABILITY: ModifierKey = ModifierKey::new("sparkle.riddle.vulnerability");

/// 谜语与谜诡采用相同的回合结束计时。敌人补位、换波、转阶段或复活时，
/// 根据花火身上的谜语补发易伤，统一在谜语到期或花火阵亡时撤销。
fn install_riddle(scene: &mut CharacterSetup<'_>, vulnerability: f64) -> Result<(), String> {
    define(scene, RIDDLE, vec![], Some(3))?;
    define(
        scene,
        VULNERABILITY,
        vec![change(Property::Vulnerability, vulnerability)],
        None,
    )?;
    let owner = scene.owner().to_owned();
    for event in [
        BattleEvent::EnemyEntered,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::Revive,
    ] {
        scene.add_trigger(Trigger::new(
            &owner,
            event,
            vec![when(
                Condition::All {
                    conditions: vec![
                        has(RIDDLE, Target::SelfUnit),
                        Condition::Not {
                            condition: Box::new(Condition::EventTargetInTeam),
                        },
                    ],
                },
                vec![grant(VULNERABILITY, Target::EventTarget)],
            )],
        ));
    }
    scene.add_trigger(Trigger {
        subject: Some(owner.clone()),
        ..Trigger::new(
            &owner,
            BattleEvent::TurnEnd,
            vec![when(
                Condition::Not {
                    condition: Box::new(has(RIDDLE, Target::SelfUnit)),
                },
                vec![revoke(VULNERABILITY)],
            )],
        )
    });
    scene.add_trigger(Trigger {
        subject: Some(owner.clone()),
        ..Trigger::new(
            owner,
            BattleEvent::Death,
            vec![revoke(RIDDLE), revoke(VULNERABILITY)],
        )
    });
    Ok(())
}

/// 安装前台面板和替换终结技。星级参数取自 GridFightFrontSkill 1306020301 至 1306020304。
///
/// 身高层数由阵容羁绊与额外身高共同确定。阿哈时刻在全队组装后才确定，
/// 因此施放时再判断笑点能否发放。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (power, base, punchlines) = match input.stars {
        1 => (125., 0.06, 10.),
        2 => (175., 0.12, 20.),
        3 => (225., 0.18, 30.),
        4 => (275., 0.24, 40.),
        _ => return Err("Sparkle requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), None, 0., 0.)?;
    let layers = height(scene.trait_status(), input)?;
    install_riddle(scene, base + 0.06 * layers)?;
    install_with(
        scene,
        input,
        team,
        vec![
            grant(RIDDLE, Target::SelfUnit),
            grant(VULNERABILITY, Target::EnemyAuraRecipients),
            when(
                Condition::HasAhaMoment,
                vec![Effect::GainPunchlines { amount: punchlines }],
            ),
        ],
    )
}
