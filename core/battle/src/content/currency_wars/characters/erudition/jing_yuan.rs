//! 货币战争景元 120402。星级决定神君初速，运营传入的召唤羁绊档位决定召唤力。
// 4.8.0 @1d1c113d0，GridFightRoleStar 120402、GridFightFrontSkill、
// GridFightBackBESkillConfig、GridFightBackRoleRank 和 GridFightTraitLayer 200602。
use crate::content::{
    characters::erudition::jing_yuan::{self as base, Rates},
    characters::support::{change, grant, when},
    prelude::*,
};
use crate::modifiers::{Lifetime, ModifierDefinition, Property, StackMode, TickUnit};

const NUMBY_SKILL: ModifierKey = ModifierKey::new("jing_yuan.numby_skill");

// 托帕的战技带 DamageTag 39。账账代打计入召唤增伤，行动主体仍为托帕。
fn numby_skill(
    scene: &mut CharacterSetup<'_>,
    owner: UnitId,
    team: &Team,
    bonus: f64,
) -> Result<(), String> {
    let Some((&topaz, _)) = team.base_ids().iter().find(|&(_, &id)| id == 1112) else {
        return Ok(());
    };
    scene
        .register_modifier(
            NUMBY_SKILL.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::ActionEnd,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
                properties: vec![change(Property::DamageBonus, bonus)],
            },
            None,
        )
        .map_err(|id| format!("conflicting Jing Yuan modifier {id}"))?;
    scene.add_trigger(Trigger {
        subject: Some(topaz.into()),
        ..Trigger::new(
            owner,
            BattleEvent::ActionStart,
            vec![when(
                Condition::ActionKind {
                    kind: ActionKind::Skill,
                },
                vec![grant(NUMBY_SKILL, Target::ActionCaster)],
            )],
        )
    });
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1., 0.05)?;
    let threshold = scene
        .trait_status()
        .iter()
        .find(|t| t.id == Some(200602))
        .map_or(0, |t| t.active_threshold);
    let (bonus, power) = match threshold {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        _ => return Err(format!("invalid summon threshold {threshold}")),
    };
    scene.add_front_strength(bonus);
    scene.add_back_strength(bonus);
    let mut r = Rates::new(b);
    r.wars = true;
    r.back = scene.row() == BattleRow::Back;
    r.speed = [120., 180., 240., 300.][i];
    if power > 0. {
        r.summon_bonus = [0.2, 0.3, 0.4, 0.5][i] + 0.2 * power;
        numby_skill(scene, b.owner, team, r.summon_bonus)?;
    }
    if r.back {
        scene.set_automatic();
        scene.ensure_base_speed(99.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        r.skill = [2., 2.5, 3.6, 5.6][i];
        r.ultimate = 2. * r.skill;
        r.talent = r.skill;
        r.crit_rate = [0.1, 0.13, 0.16, 0.19][i];
        r.crit_damage = [0.25, 0.35, 0.45, 0.55][i];
    } else {
        // 前台只替换天赋，四星一级为 135%，十级为 270%。
        r.talent = [0.6, 0.75, 1.08, 1.35][i] * r.talent / 0.33;
    }
    base::install_kit(scene, b, r)
}
