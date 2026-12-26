//! S2 巡猎三月七。前台使用本体技能，后台在全队装备就绪后选择师父并转化强度。

use crate::{
    content::{
        characters::{
            hunt::march_7th_hunt::{self as base, Kit, MASTER, STUDENT},
            support::{change, grant, has, when},
        },
        prelude::*,
    },
    modifiers::{CurrencyWarsProperty as CW, Property},
};
use Target::{ContextTarget, SelfUnit};

const GROWTH: VariableKey = VariableKey::new(4, "march_7th_hunt.growth");
const PASSIVE: ModifierKey = ModifierKey::new("march_7th_hunt.passive");

/// 从已结束的战斗读取巡猎三月七的累计后台强度增量。
///
/// `owner` 是本场后台三月七的实例。返回值含入场前的累计量，可直接写入下场的
/// [TeamBuild::march_7th_hunt_growth]。结算时读取师父未计转化的有效强度，
/// 无师父时保留已有累计量。重复读取同一结果会得到相同数值。
///
/// # 错误
///
/// 战斗未完成、找不到对应的后台三月七或结算数值无效时返回错误。
///
/// # 示例
///
/// ```
/// use battle_core::content::{TeamBuild, march_7th_hunt_growth};
/// use battle_core::model::{BattleResult, UnitId};
///
/// fn carry(result: &BattleResult, march: UnitId, next: &mut TeamBuild) -> Result<(), String> {
///     next.march_7th_hunt_growth = march_7th_hunt_growth(result, march)?;
///     Ok(())
/// }
/// ```
pub fn march_7th_hunt_growth(result: &BattleResult, owner: UnitId) -> Result<f64, String> {
    if result.outcome == Outcome::Incomplete {
        return Err("cannot settle March 7th growth from an incomplete battle".into());
    }
    let unit = result
        .units
        .iter()
        .find(|u| u.ally && u.id == owner)
        .ok_or_else(|| format!("missing March 7th {owner:?}"))?;
    let prior = unit
        .dynamic_values
        .get(&GROWTH.into())
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or_else(|| format!("invalid March 7th growth for {owner:?}"))?;
    let master = result.units.iter().find(|u| {
        u.ally
            && u.modifiers
                .iter()
                .any(|m| m.source == EventId::Unit(owner) && m.id == MASTER.name())
    });
    let total = if let Some(master) = master {
        let front = master
            .unconverted_strength
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("invalid master strength for {:?}", master.id))?;
        prior + 0.08 * front
    } else {
        prior
    };
    if !total.is_finite() {
        return Err("March 7th growth overflow".into());
    }
    Ok(total)
}

/// 按星级与站位安装技能，后台形态在入场时应用此前累计的强度。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1.25, 0.05)?;
    if scene.row() == BattleRow::Front {
        return base::install(scene, b, reg, team);
    }
    let growth = team.input.march_7th_hunt_growth;
    if !growth.is_finite() || growth < 0. {
        return Err("invalid March 7th growth".into());
    }
    scene.set_automatic();
    scene.disable_energy();
    scene.ensure_base_speed(102.);
    scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    let speed = [0.1, 0.15, 0.2, 0.25][i];
    base::register(
        scene,
        MASTER,
        vec![
            change(Property::SpeedAddedRatio, speed),
            change(Property::CurrencyWars(CW::DamageBonus), speed),
            change(
                Property::CurrencyWars(CW::FrontStrengthFromSource),
                [0.4, 0.5, 0.6, 0.7][i],
            ),
        ],
    )?;
    let mut passive = vec![change(
        Property::CurrencyWars(CW::BackStrengthBonus),
        growth / strength,
    )];
    if b.eidolons >= 1 {
        passive.push(change(Property::SpeedAddedRatio, 0.1));
    }
    if b.eidolons >= 4 {
        passive.push(change(Property::DamageBonus, 0.5));
    }
    if b.eidolons >= 6 {
        passive.push(change(Property::CritDamage, 0.5));
    }
    base::register(scene, PASSIVE, passive)?;
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![grant(PASSIVE, SelfUnit)],
    );
    let kit = Kit {
        build: b,
        team,
        fixed_masters: Kit::fixed_masters(scene, team),
        back: true,
        additional: [2., 2.5, 3.6, 5.6][i],
        enhanced: [1.2, 1.5, 2.16, 3.36][i],
    };
    kit.common(scene)?;
    scene.after_equipment(bind_master);
    scene.set_variable(GROWTH, growth)?;
    Ok(())
}

fn score(carry: f64) -> f64 {
    if carry < 0.5 {
        0.01
    } else if carry < 5. {
        1.
    } else if carry < 50. {
        10.
    } else {
        20.
    }
}

/// 指定师父须在前台。未指定或需要重选时按前台强度和输出权重排序。
fn bind_master(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let desired = team.input.march_7th_hunt_master;
    let candidates: Vec<_> = scene
        .participants()
        .filter(|(index, _)| scene.ally_row(*index) == BattleRow::Front)
        .map(|(_, unit)| unit.id)
        .collect();
    if desired.is_some_and(|id| !candidates.contains(&id)) {
        return Err("March 7th requires a front row master".into());
    }
    for id in candidates {
        let panel = scene.participant_panel(id).ok_or("missing master panel")?;
        let front = panel.strength();
        let carry = team.input.scores.get(&id).map_or(0., |x| x.damage_carry);
        if scene.set_target_score(id, front * score(carry)).is_some() {
            return Err(format!("duplicate March 7th score for {id:?}"));
        }
    }
    let choose = |id: Option<UnitId>| Effect::WithTargets {
        selection: TargetSelection {
            area: id.map_or(TargetArea::RosterRow(BattleRow::Front), TargetArea::Ally),
            order: if id.is_some() {
                TargetOrder::Formation
            } else {
                TargetOrder::HighestScore
            },
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: base::bind(ContextTarget),
    };
    scene.add_opening(
        priority::EnterBattle::CharacterInsert,
        vec![choose(desired)],
    );
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::TurnStart,
        vec![when(
            Condition::Not {
                condition: Box::new(has(STUDENT, SelfUnit)),
            },
            vec![choose(None)],
        )],
    ));
    Ok(())
}
