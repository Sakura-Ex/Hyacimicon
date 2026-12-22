use crate::model::*;
use std::collections::BTreeMap;

pub(crate) fn set_panel_base(
    panel: &mut CurrencyWarsPanel,
    stars: u8,
    eidolons: u8,
) -> Result<(), String> {
    if eidolons > 6 {
        return Err("Jade requires 0 to 6 eidolons".into());
    }
    let (front, back) = super::strength(stars)?;
    panel.set_base(Some(front), Some(back), 0.75, 0.05);
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    i: usize,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    let panel = &mut scene.mechanics.currency_wars[i];
    set_panel_base(panel, input.stars, input.eidolons)?;
    let scores = scene
        .allies
        .iter()
        .enumerate()
        .filter(|(index, _)| scene.mechanics.line_row(*index) == Some(BattleRow::Front))
        .filter_map(|(_, unit)| {
            let score = team.input.scores.get(&unit.id)?;
            Some((
                unit.id.clone(),
                JadeTargetScore {
                    max_skill_tag_weight: score.max_skill_tag_weight,
                    damage_carry: score.damage_carry,
                },
            ))
        })
        .collect();
    install_back(scene, &input.owner, input.stars, None, &scores)
}

pub(crate) fn install_back(
    scene: &mut CharacterSetup<'_>,
    owner: &str,
    stars: u8,
    collector: Option<&str>,
    scores: &BTreeMap<String, JadeTargetScore>,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let index = scene
        .allies
        .iter()
        .position(|u| u.id == owner)
        .ok_or_else(|| format!("missing Jade ally {owner:?}"))?;
    let in_row = |i, row| m.line_row(i) == Some(row);
    let jade = &scene.allies[index];
    let energy = jade.max_energy;
    let eidolons = m.currency_wars.get(index).map_or(0, |p| p.eidolons);
    if !in_row(index, BattleRow::Back)
        || !jade.actions.is_empty()
        || !energy.is_finite()
        || energy <= 0.0
        || eidolons > 6
        || m.ultimate_resources.contains_key(owner)
    {
        return Err(format!(
            "incompatible Jade back configuration for {owner:?}"
        ));
    }
    // 这里只校验初始阵容。自动选人留到开战回调，按当时的实际阵位选取。
    let (index_in_roster, _) = scene
        .allies
        .iter()
        .enumerate()
        .find(|(i, u)| {
            in_row(*i, BattleRow::Front)
                && u.initial_hp > 0.0
                && collector.is_none_or(|id| id == u.id)
        })
        .ok_or("Jade requires a living front character as Debt Collector")?;
    for id in scores.keys() {
        if !scene
            .allies
            .iter()
            .enumerate()
            .any(|(i, u)| u.id == *id && in_row(i, BattleRow::Front))
        {
            return Err(format!("invalid Jade front candidate {id:?}"));
        }
    }
    let kit = super::back(
        owner,
        stars,
        collector.map(|_| index_in_roster),
        energy,
        eidolons,
        scores,
    )?;
    if kit
        .modifiers
        .keys()
        .any(|id| m.modifier_definitions.contains_key(id))
        || m.dynamic_values
            .get(owner)
            .is_some_and(|vars| kit.variables.keys().any(|key| vars.contains_key(key)))
    {
        return Err(format!("conflicting Jade rules for {owner:?}"));
    }
    // 显式站位优先。保留调用方已组装的强度和修正，避免覆盖装备与手算面板。
    if let Some(panel) = m.currency_wars.get_mut(index) {
        panel.row = BattleRow::Back;
    }
    m.automatic_allies.insert(owner.into());
    m.dynamic_values
        .entry(owner.into())
        .or_default()
        .extend(kit.variables);
    m.modifier_definitions.extend(kit.modifiers);
    m.triggers.extend(kit.triggers);
    scene.allies[index].actions.extend(kit.actions);
    Ok(())
}
