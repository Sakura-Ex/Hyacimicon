//! 4.7 S2 151002。GridFightRoleStar、GridFightFrontSkill 04/99/98、
//! Avatar_GridFight_S2_HimekoNova_00_Ability 与 GameCoreConstValue。
use crate::{
    characters::erudition::himeko_departure::partner_judgment,
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

fn partners(team: &Team) -> Vec<String> {
    // 同行按 AstralExpress_Model_01、02 和帕姆王 62560 判定，转职不改变身份。
    team.base_ids
        .iter()
        .filter(|&(_, &id)| id == 6042 || partner_judgment(id).is_some())
        .map(|(owner, _)| owner.clone())
        .collect()
}

pub(crate) fn install(
    scene: &mut Scenario,
    build: &CharacterBuild,
    team: &Team,
    partner_effects: Vec<Effect>,
) -> Result<(), String> {
    let (base, crit, per_star) = match build.stars {
        1 => (175., 1., 0.08),
        2 => (280., 1.5, 0.15),
        3 => (500., 2., 0.30),
        _ => return Err("Himeko Departure requires 1 to 3 stars".into()),
    };
    let index = scene
        .allies
        .iter()
        .position(|unit| unit.id == build.owner)
        .ok_or("missing Himeko Departure owner")?;
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Himeko Departure panel")?;
    panel.front.base = base;
    panel.base_correction = 0.25;
    panel.correction_per_eidolon = 0.;
    if m.trait_status
        .iter()
        .any(|t| t.id == Some(100502) && t.active_threshold > 0)
    {
        let stars = team
            .input
            .trailblaze_stars
            .ok_or("active Trailblaze requires team star total")?;
        panel.front.bonus += per_star * f64::from(stars);
    }

    let id = format!("himeko_departure.team_crit.{}", build.owner);
    if m.modifier_definitions.contains_key(&id) || m.status_rules.contains_key(&id) {
        return Err(format!("conflicting Himeko Departure modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.clone(),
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
            burn_ratio: None,
        },
    );
    let assist = m
        .assist_skills
        .get_mut(&build.owner)
        .ok_or("missing Himeko Departure assist skill")?;
    assist.partners = partners(team);
    assist.partner_effects = partner_effects;
    // SkillPC01_Judgement 的 OnAfterSkillUse 只排除自身。同行另行决定裁决与后台权限。
    // 配置允许覆盖倒下与不可选的参战队员，包含后台。
    assist.other_effects.push(Effect::AddModifier {
        id,
        stacks: Expression::Constant { value: 1. },
        target: Target::ParticipantRoster,
    });
    Ok(())
}
