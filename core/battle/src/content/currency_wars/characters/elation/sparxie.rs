//! 按货币战争星级设置火花的普攻借用、笑点、后台自动行动与乐队加速。

use crate::{
    content::{
        characters::{elation::sparxie::Kit, n},
        prelude::*,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const BAND: ModifierKey = ModifierKey::new("sparxie.band");

/// 应用星级和阵位参数后安装火花的技能，并按当前羁绊档位登记乐队增益。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&b.stars) {
        return Err("invalid Sparxie stars".into());
    }
    let i = usize::from(b.stars - 1);
    let power = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(power), Some(power), 0., 0.)?;
    let mut kit = Kit::base(b, team);
    kit.borrow([0.6, 0.7, 0.8, 1.][i], [2., 4., 8., 12.][i]);
    if scene.row() == BattleRow::Back {
        scene.set_automatic();
        scene.ensure_base_speed(107.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        scene.set_energy_pool(140., scene.unit().initial_energy)?;
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        kit.backstage(
            [[1., 0.2], [1.25, 0.25], [1.8, 0.36], [2.25, 0.45]][i],
            [0.6, 0.75, 1.08, 1.68][i],
            [0.25, 0.3125, 0.45, 0.7][i],
            [0.06, 0.07, 0.08, 0.09][i],
            [4., 4., 5., 5.][i],
        );
    }
    kit.install_with(scene, b, team)?;
    band(scene, team)
}

/// 依照实际参战成员的星级确定各自加速层数。复活时按同样规则重施。
fn band(scene: &mut CharacterSetup<'_>, team: &Team) -> Result<(), String> {
    if !scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(101102) && matches!(t.active_threshold, 1 | 4))
    {
        return Ok(());
    }
    scene.prepare_ally_speeds();
    scene
        .register_modifier(
            BAND.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 5,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::SpeedAddedRatio,
                    value: n(0.08),
                }],
            },
            None,
        )
        .map_err(|id| format!("duplicate modifier {id}"))?;
    let mut effects = Vec::new();
    for (_, unit) in scene.participants() {
        let factor = match team.stars.get(&unit.id).copied() {
            Some(2) => 2.,
            Some(3) => 3.,
            Some(4) => 5.,
            _ => 1.,
        };
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllyIncludingUnselectable(unit.id),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::AddModifier {
                id: BAND.into(),
                stacks: n(factor),
                target: Target::ContextTarget,
            }],
        });
    }
    scene.add_opening(priority::EnterBattle::StageBuff, effects.clone());
    scene.add_speed_aura(Trigger::new(scene.owner(), BattleEvent::Revive, effects));
    Ok(())
}
