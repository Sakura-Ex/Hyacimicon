use crate::model::{
    character_registration, waiting, BattlePosition, BattleRow, CharacterBuild, CharacterForm,
    Scenario, TeamBuild,
};

pub(crate) const ROLE: u32 = 140802;

/// 4.7 GridFightRoleBasicInfo、GridFightTraitConstValueS2 的黄金裔名单和
/// GridFightPhanionUniqueTrait。特殊表已含加成，直接查表保留高星特例。
pub fn phainon_flame_value(role: u32, stars: u8) -> Option<u32> {
    let values: &[u32] =
        match role {
            140502 | 141202 | 141302 => &[3, 7, 18, 47],
            100402 | 111202 | 120402 | 121002 | 122202 | 122402 | 122502 | 130702 | 131502
            | 150102 | 150302 => &[2, 6, 14, 36],
            140402 | 141002 => &[4, 10, 28, 73],
            110502 | 121102 | 122102 | 130602 | 130902 | 131002 | 131302 | 140102 | 150502
            | 151202 => &[3, 8, 21, 56],
            140602 | 140702 => &[5, 14, 45],
            120302 | 120802 | 121202 | 121802 | 122002 | 131702 | 132102 | 150202 | 150602
            | 800902 => &[4, 11, 35],
            140302 | 140902 | 141502 => &[7, 17, 260],
            110302 | 120502 | 121702 | 130402 | 130802 | 150702 | 151002 | 151302 | 121502
            | 151112 => &[5, 13, 200],
            140202 | 140802 | 141402 => &[8, 26, 3355, 6330],
            100502 | 110702 | 121402 | 150402 | 131402 | 121302 | 604202 | 151122 | 151132 => {
                &[6, 20, 1000, 5000]
            }
            _ => return None,
        };
    values.get(usize::from(stars.checked_sub(1)?)).copied()
}

/// 在装备、技能和召唤物安装前确定参战者，保留原格号和整队羁绊。
pub(crate) fn enter(
    scene: &mut Scenario,
    slots: &mut Vec<Option<&CharacterBuild>>,
    team: &mut TeamBuild,
) -> Result<Vec<usize>, String> {
    let mut retained: Vec<_> = (0..slots.len()).collect();
    let Some(owner) = slots.iter().position(|b| b.is_some_and(|b| b.id == ROLE)) else {
        return Ok(retained);
    };
    let m = &mut scene.mechanics;
    if m.line_row(owner) != Some(BattleRow::Front) {
        return Ok(retained);
    }
    let n = slots.len();
    for len in [
        m.currency_wars.len(),
        m.ally_positions.len(),
        m.opening_ally_shield_percent.len(),
        m.ally_damage_percent.len(),
    ] {
        if len != 0 && len != n {
            return Err("expected one entry per ally before Phainon conversion".into());
        }
    }
    let mut next = [0; 2];
    let mut positions = Vec::with_capacity(n);
    let mut converted = Vec::new();
    for (i, &entry) in slots.iter().enumerate() {
        let fixed = entry
            .and_then(|b| character_registration(b.id))
            .filter(|reg| reg.form != CharacterForm::FrontOrBack)
            .map(|reg| reg.row);
        let row = fixed.unwrap_or_else(|| m.ally_row(i));
        if entry.is_some() && !m.ally_positions.is_empty() && m.line_row(i) != Some(row) {
            return Err(format!(
                "incompatible position for {:?}",
                scene.allies[i].id
            ));
        }
        if let Some(panel) = m.currency_wars.get_mut(i) {
            panel.row = row;
        }
        let slot = &mut next[usize::from(row == BattleRow::Back)];
        positions.push(BattlePosition::Line { row, slot: *slot });
        *slot += 1;
        if i == owner || row != BattleRow::Front || m.line_row(i).is_none() {
            continue;
        }
        let build = entry.ok_or("missing front ally build for Phainon conversion")?;
        let unit = &scene.allies[i];
        if (!unit.actions.is_empty() && !waiting(&unit.actions))
            || m.memosprites.iter().any(|s| s.owner == unit.id)
            || m.traditional_summons.iter().any(|s| s.owner == unit.id)
            || m.aha.as_ref().is_some_and(|star| star.owner == unit.id)
        {
            return Err(format!("expected unconfigured front ally {:?}", unit.id));
        }
        if build.id == ROLE {
            return Err("multiple front Phainon owners".into());
        }
        let value = phainon_flame_value(build.id, build.stars)
            .ok_or_else(|| format!("missing Phainon conversion value for {}", build.id))?;
        team.phainon_flame = team
            .phainon_flame
            .checked_add(value)
            .ok_or("Phainon flame overflow")?;
        converted.push(i);
    }
    if converted.is_empty() {
        return Ok(retained);
    }
    if m.ally_positions.is_empty() {
        m.ally_positions = positions;
    }
    m.validate_positions(n)?;
    for i in converted.into_iter().rev() {
        let id = scene.allies.remove(i).id;
        retained.remove(i);
        slots.remove(i);
        m.ally_positions.remove(i);
        if !m.currency_wars.is_empty() {
            m.currency_wars.remove(i);
        }
        if !m.ally_damage_percent.is_empty() {
            m.ally_damage_percent.remove(i);
        }
        if !m.opening_ally_shield_percent.is_empty() {
            m.opening_ally_shield_percent.remove(i);
        }
        team.scores.remove(&id);
        if team
            .twin_dragons
            .as_ref()
            .is_some_and(|p| p.imbibitor == id || p.companion == id)
        {
            team.twin_dragons = None;
        }
        for moment in team.moment.iter_mut().chain(&mut m.aha_moment) {
            moment.elation.remove(&id);
            moment.performers.retain(|p| p.owner != id);
        }
        if m.aha.is_none()
            && m.aha_moment
                .as_ref()
                .is_some_and(|a| a.performers.is_empty())
        {
            m.aha_moment = None;
        }
        m.triggers
            .retain(|t| t.owner != id && t.subject.as_ref() != Some(&id));
        m.element_profiles.remove(&id);
        m.base_attack.remove(&id);
        m.base_speed.remove(&id);
        m.base_defense.remove(&id);
        m.dynamic_values.remove(&id);
        m.automatic_allies.remove(&id);
        m.ultimate_resources.remove(&id);
        m.ultimate_priority.remove(&id);
        m.support_costs.remove(&id);
        m.ally_target_actions.remove(&id);
        m.enemy_target_modifiers.remove(&id);
        m.skill_point_substitutes.remove(&id);
        m.basic_enhancements.remove(&id);
    }
    Ok(retained)
}
