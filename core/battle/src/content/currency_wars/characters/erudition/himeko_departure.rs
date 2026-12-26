//! 4.7 S2 151002。GridFightRoleStar、GridFightFrontSkill 04/99/98、
//! Avatar_GridFight_S2_HimekoNova_00_Ability 与 GameCoreConstValue。
use crate::{
    content::characters::erudition::himeko_departure::{
        self as base, partner_judgment, AssistRules,
    },
    content::prelude::*,
    expression::Expression,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

/// 参战同行按最终阵容顺序排列，助战时从 1 开始记录 `partner_index`。
fn partners(team: &Team) -> Vec<UnitId> {
    // 同行按 AstralExpress_Model_01、02 和帕姆王 62560 判定，转职不改变身份。
    team.base_ids()
        .iter()
        .filter(|&(_, &id)| id == 6042 || partner_judgment(id).is_some())
        .map(|(&owner, _)| owner)
        .collect()
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let id = format!("himeko_departure.team_crit.{}", scene.owner());
    let mut skill = base::registration(build);
    skill.other_effects.push(base::extra_beam(6.));
    skill.partners = partners(team);
    skill.partner_effects = base::switch(true);
    // SkillPC01_Judgement 的 OnAfterSkillUse 只排除自身。同行另行决定裁决与后台权限。
    // 配置允许覆盖倒下与不可选的参战队员，包含后台。
    skill.other_effects.push(Effect::AddModifier {
        id: id.clone(),
        stacks: Expression::Constant { value: 1. },
        target: Target::ParticipantRoster,
    });
    let rules = AssistRules {
        skill,
        attack_alias: Some(AttackType::Ultimate),
        annihilation: false,
        // AssistBonus.OnPhase1 每次清除上回合累计的附加次数。
        turn_start: vec![base::reset_beams()],
    };
    base::install_actions(scene, build, rules)?;
    let (base, crit, per_star) = match build.stars {
        1 => (175., 1., 0.08),
        2 => (280., 1.5, 0.15),
        3 => (500., 2., 0.30),
        _ => return Err("Himeko Departure requires 1 to 3 stars".into()),
    };
    scene
        .set_panel_base(Some(base), None, 0.25, 0.)
        .map_err(|_| "missing Himeko Departure panel")?;
    if scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(100502) && t.active_threshold > 0)
    {
        let stars = team
            .input
            .trailblaze_stars
            .ok_or("active Trailblaze requires team star total")?;
        scene.add_front_strength(per_star * f64::from(stars));
    }

    scene
        .register_modifier(
            &id,
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::Death,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                properties: [Property::CritDamage, Property::SkillCritDamage]
                    .into_iter()
                    .map(|property| PropertyChange {
                        property,
                        value: Expression::Constant { value: crit },
                    })
                    .collect(),
            },
            None,
        )
        .map_err(|id| format!("conflicting Himeko Departure modifier {id}"))?;
    base::ultimate::install(scene, build)
}
