//! 货币战争 S2 前台知更鸟（130902）。
//! 依据 4.8.0 正式服 1d1c113d0 的 GridFightRoleStar、GridFightFrontSkill
//! 13090202、13090203、13090299 各星级和 Avatar_GridFight_S2_Robin_00_Ability。

use crate::{
    content::characters::{
        harmony::robin::{install_with, Tuning, TIME},
        n, set, var,
    },
    content::prelude::*,
    expression::Expression as Expr,
};

/// 协奏倒计时的加速层数，每轮重新开始，上限取自 BESpeedUp。
const HASTE: VariableKey = VariableKey::new(1, "robin.haste");

/// 满能后每次攻击改为累加倒计时速度。以初速为基数加算，变速保留剩余路程。
fn charge(speed: f64, energy: f64) -> Effect {
    Effect::Conditional {
        condition: Condition::Compare {
            left: Expr::TargetEnergy {
                target: Target::SelfUnit,
            },
            comparison: Comparison::GreaterEqual,
            right: Expr::TargetMaxEnergy {
                target: Target::SelfUnit,
            },
        },
        then_effects: vec![
            set(
                HASTE.name(),
                Expr::Minimum {
                    left: n(99.).into(),
                    right: Expr::Add {
                        left: var(HASTE.name()).into(),
                        right: n(1.).into(),
                    }
                    .into(),
                },
            ),
            Effect::SetTimerSpeed {
                key: TIME.into(),
                speed: Expr::Add {
                    left: n(90.).into(),
                    right: Expr::Multiply {
                        left: n(90. * speed).into(),
                        right: var(HASTE.name()).into(),
                    }
                    .into(),
                },
            },
        ],
        else_effects: vec![Effect::RegenerateEnergy {
            amount: n(energy),
            target: Target::SelfUnit,
        }],
    }
}

/// 开战时发动一次同星级战技。协奏内，前后台攻击均可触发额外回能或加速。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _registration: &CharacterRegistration,
    _team: &Team,
) -> Result<(), String> {
    let (power, skill, attack, flat, ratio, speed, energy) = match b.stars {
        1 => (125., 0.25, 0.12, 40., 0.72, 0.10, 2.),
        2 => (200., 0.35, 0.168, 56., 0.9, 0.15, 2.5),
        3 => (275., 0.45, 0.216, 72., 1.296, 0.20, 3.),
        4 => (350., 0.55, 0.264, 88., 2.016, 0.25, 3.5),
        _ => return Err("Robin requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), None, 0., 0.)?;
    install_with(
        scene,
        b,
        Tuning {
            skill,
            attack,
            flat,
            ratio,
        },
        true,
        vec![HASTE],
        vec![charge(speed, energy)],
    )
}
