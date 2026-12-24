//! 4.7 S2 GridFightRoleStar 121402、GridFightFrontSkill 12140203/04/99。
//! 判官天平在 PassiveSkillC01 中按队伍人数分支，与星魂无关。
use crate::{
    characters::destruction::xueyi::{self, Rules},
    expression::Expression as Expr,
    model::*,
};

const USES: &str = "xueyi.shackle_coffin_uses";

fn shackle_coffin(stars: u8) -> Result<Effect, String> {
    let (duration_av, limit) = match stars {
        1 => (25., 2.),
        2 => (25., 3.),
        3 => (999., 1.),
        _ => return Err("Xueyi requires 1 to 3 stars".into()),
    };
    let uses = Expr::Variable { key: USES.into() };
    Ok(Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::Not {
                    condition: Box::new(Condition::EnemyTimelineSuspended),
                },
                Condition::Compare {
                    left: uses.clone(),
                    comparison: Comparison::Less,
                    right: Expr::Constant { value: limit },
                },
            ],
        },
        then_effects: vec![
            Effect::SuspendEnemyActions { duration_av },
            Effect::SuspendCycleCountdown { duration_av },
            Effect::SetDynamicValue {
                key: USES.into(),
                target: Target::SelfUnit,
                value: Expr::Add {
                    left: uses.into(),
                    right: Expr::Constant { value: 1. }.into(),
                },
            },
        ],
        else_effects: vec![],
    })
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let after_ultimate = shackle_coffin(input.stars)?;
    scene.set_value(USES.into(), 0.);
    let i = usize::from(input.stars - 1);
    scene.set_panel_base(Some([200., 320., 2000.][i]), None, 1.25, 0.)?;
    let members = |id| {
        scene
            .trait_status()
            .iter()
            .find(|entry| entry.id == Some(id))
            .map_or(0, |entry| entry.members)
    };
    let (damage, efficiency) = if members(200502) > members(100102) {
        (1., 0.5)
    } else {
        (1.5, 0.)
    };
    let rules = Rules {
        bounce_ratio: [0.6, 0.75, 6.][i] * damage,
        finisher_ratio: Some([0.5, 0.625, 5.][i] * damage),
        follow_up_efficiency: efficiency,
        follow_up_toughness: 10. / 3.,
        bounce_hits: 6,
        break_bonus: Some([1., 2., 5.][i]),
        ignore_weakness: 0.5,
        // 二星终结技采用 10% 成长，其他两档每级增加初始倍率的 1/15。
        ultimate_base: [1.5, 1.5625, 15.][i],
        ultimate_step: [0.1, 0.15625, 1.][i],
        bonus_multiplier: [1., 1.5, 2.][i],
        after_ultimate: vec![after_ultimate],
        ally_toughness_gain: 2.,
        ally_hit_gain: Some(1.),
        prioritize_unbroken: false,
    };
    xueyi::install_with(scene, input, &rules)
}
