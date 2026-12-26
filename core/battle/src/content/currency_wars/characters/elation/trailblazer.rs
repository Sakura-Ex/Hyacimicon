//! 货币战争 S2 欢愉开拓者（800902），男女主角共用同一玩法条目。
//! 依据 4.8.0 TurnBasedGameData@1d1c113d0 的 GridFightRoleStar、GridFightFrontSkill、
//! GridFightBackBESkillConfig 和 GridFightBackRoleRank。前后台共用本体动作与升格结算。
mod encore;

use crate::{
    content::characters::{
        elation::trailblazer::{Kit, ULTIMATE},
        n,
    },
    content::prelude::*,
    mechanics::attributes::Attribute,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

/// 天赋光环按主命途二选一，欢愉队员获得欢愉度，其余队员获得通用增伤。
const ELATION: ModifierKey = ModifierKey::new("trailblazer_elation/team_elation");
const DAMAGE: ModifierKey = ModifierKey::new("trailblazer_elation/team_damage");

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties,
            },
            None,
        )
        .map_err(|id| format!("duplicate Trailblazer modifier {id}"))
}

fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        stacks: n(1.),
        target,
    }
}

/// 参战者按组装时确认的命途分配光环。新入场的忆灵获得增伤，重复施加只刷新一层。
fn aura(scene: &mut CharacterSetup<'_>, team: &Team, ratio: f64) -> Result<(), String> {
    for (key, property) in [
        (ELATION, Property::Bonus(Attribute::Elation)),
        (DAMAGE, Property::DamageBonus),
    ] {
        define(
            scene,
            key,
            vec![PropertyChange {
                property,
                value: n(ratio),
            }],
        )?;
    }
    // 默认光环覆盖在场忆灵和初始队员，排除战斗事件。欢愉主命途替换本来源的增伤。
    let mut effects = vec![apply(DAMAGE, Target::TeamAuraRecipients)];
    for (_, unit) in scene.participants() {
        if team.paths.get(&unit.id) != Some(&CharacterPath::Elation) {
            continue;
        }
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllyIncludingUnselectable(unit.id),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![
                Effect::RemoveModifier {
                    id: DAMAGE.into(),
                    target: Target::ContextTarget,
                    from_any_source: false,
                },
                apply(ELATION, Target::ContextTarget),
            ],
        });
    }
    scene.add_opening(priority::EnterBattle::GlobalBuff, effects.clone());
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::MemospriteEnter,
        vec![Effect::Conditional {
            condition: Condition::EventTargetInTeam,
            then_effects: vec![apply(DAMAGE, Target::EventTarget)],
            else_effects: vec![],
        }],
    ));
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::Death,
            vec![
                Effect::RevokeModifier { id: ELATION.into() },
                Effect::RevokeModifier { id: DAMAGE.into() },
            ],
        )
    });
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::Revive,
        vec![Effect::Conditional {
            condition: Condition::EventTargetInTeam,
            then_effects: effects,
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 一至三星的前后台强度为 150、240、330，独立于角色养成的伤害修正为 50%。
/// 前台保留本体技能等级，后台由 62627 号战斗事件提供整套技能和速度倍率。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=3).contains(&b.stars) {
        return Err("invalid Elation Trailblazer stars".into());
    }
    let i = usize::from(b.stars - 1);
    let strength = [150., 240., 330.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.5, 0.)?;
    let mut kit = Kit::base(b);
    kit.borrow = 1.;
    kit.back = scene.row() == BattleRow::Back;
    let power = scene
        .participants()
        .filter(|(i, _)| !kit.back || scene.line_row(*i) == Some(BattleRow::Front))
        .map(|(_, u)| {
            (
                u.id,
                team.input
                    .scores
                    .get(&u.id)
                    .map_or(0., |score| score.carry_weight),
            )
        })
        .collect();
    if kit.back {
        // GridFightSpecialModify 800902291 至 800902293 只改主角光环的前两项。
        kit.enhanced_manifold = crate::content::characters::elation::aha::enhanced_passive(team);
        scene.set_automatic();
        scene.scale_speed([1.6, 2., 2.4][i]);
        // 后台三魂、五魂各为全队提供 3% 独立增幅，技能倍率按星级取值。
        let bonus = 0.03 * f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
        scene.add_team_multiplier(bonus, bonus);
        kit.skill = [0.6, 0.75, 1.08][i];
        kit.banger = [20., 25., 35.][i];
        kit.crit = 0.5;
        kit.fixed = [20., 30., 40.][i];
        kit.points = 3.;
        kit.talent = [0.3, 0.375, 0.54][i];
        kit.bounce = kit.talent;
    } else {
        kit.points = [3., 4., 6.][i];
        kit.talent *= [1., 1.25, 1.8][i];
    }
    aura(scene, team, [0.2, 0.4, 0.8][i])?;
    encore::install(scene, b.stars)?;
    kit.install(scene, b, team)?;
    scene.set_ally_random_bonus(ULTIMATE, power, 250.)
}
