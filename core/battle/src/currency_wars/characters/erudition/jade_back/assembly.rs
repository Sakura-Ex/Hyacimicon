use crate::model::*;
use std::collections::BTreeMap;

const CORRECTION: f64 = 0.75;
const PER_EIDOLON: f64 = 0.05;

// 单独创建基础面板时使用，已入场的实例由 CharacterSetup 写入。
pub(crate) fn set_panel_base(
    panel: &mut CurrencyWarsPanel,
    stars: u8,
    eidolons: u8,
) -> Result<(), String> {
    if eidolons > 6 {
        return Err("Jade requires 0 to 6 eidolons".into());
    }
    let (front, back) = super::strength(stars)?;
    panel.set_base(Some(front), Some(back), CORRECTION, PER_EIDOLON);
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (front, back) = super::strength(input.stars)?;
    scene.set_panel_base(Some(front), Some(back), CORRECTION, PER_EIDOLON)?;
    let scores = scene
        .participants()
        .filter(|(index, _)| scene.line_row(*index) == Some(BattleRow::Front))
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
    install_back(scene, input.stars, None, &scores)
}

pub(crate) fn install_back(
    scene: &mut CharacterSetup<'_>,
    stars: u8,
    collector: Option<&str>,
    scores: &BTreeMap<String, JadeTargetScore>,
) -> Result<(), String> {
    let owner = scene.owner();
    let in_row = |i, row| scene.line_row(i) == Some(row);
    let jade = scene.unit();
    let energy = jade.max_energy;
    let eidolons = scene.panel().map_or(0, |p| p.eidolons);
    if !in_row(scene.index(), BattleRow::Back)
        || !jade.actions.is_empty()
        || !energy.is_finite()
        || energy <= 0.0
        || eidolons > 6
        || scene.has_ultimate_resource()
    {
        return Err(format!(
            "incompatible Jade back configuration for {owner:?}"
        ));
    }
    // 这里只校验初始阵容。自动选人留到开战回调，按当时的实际阵位选取。
    let (index_in_roster, _) = scene
        .participants()
        .find(|(i, u)| {
            in_row(*i, BattleRow::Front)
                && u.initial_hp > 0.0
                && collector.is_none_or(|id| id == u.id)
        })
        .ok_or("Jade requires a living front character as Debt Collector")?;
    for id in scores.keys() {
        if !scene
            .participants()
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
    if kit.modifiers.keys().any(|id| scene.modifier_id_in_use(id))
        || kit.variables.keys().any(|key| scene.value(key).is_some())
    {
        return Err(format!("conflicting Jade rules for {owner:?}"));
    }
    // 显式站位优先。保留调用方已组装的强度和修正，避免覆盖装备与手算面板。
    scene.sync_panel_row();
    scene.set_automatic();
    for (key, value) in kit.variables {
        scene.set_value(key, value);
    }
    for (id, definition) in kit.modifiers {
        scene
            .register_modifier(&id, definition, None)
            .map_err(|_| format!("conflicting Jade rules for {:?}", scene.owner()))?;
    }
    scene.add_opening(priority::EnterBattle::CharacterInsert, kit.opening);
    scene.set_insert_ability_priority(JADE_FOLLOW_UP, InsertAbilityPriority::Attack);
    scene.add_triggers(kit.triggers);
    scene.add_persistent_listener(kit.charged.0, kit.charged.1);
    scene.set_actions(kit.actions.into());
    Ok(())
}
