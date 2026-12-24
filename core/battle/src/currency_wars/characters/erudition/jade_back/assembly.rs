use crate::model::*;

const CORRECTION: f64 = 0.75;
const PER_EIDOLON: f64 = 0.05;

/// 按整队输入设置翡翠的后台面板，并登记前台候选人的收债评分。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (front, back) = super::strength(input.stars)?;
    scene.set_panel_base(Some(front), Some(back), CORRECTION, PER_EIDOLON)?;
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
    // 开战和重签按当时的阵位选择收债人，组装时先确认有存活的前台队员。
    if !scene
        .participants()
        .any(|(i, u)| in_row(i, BattleRow::Front) && u.initial_hp > 0.0)
    {
        return Err("Jade requires a living front character as Debt Collector".into());
    }
    let scores = scene
        .participants()
        .filter(|(i, _)| in_row(*i, BattleRow::Front))
        .filter_map(|(_, unit)| team.input.scores.get_key_value(&unit.id));
    let kit = super::back(owner, input.stars, energy, eidolons, scores)?;
    if kit.modifiers.keys().any(|id| scene.modifier_id_in_use(id))
        || kit.variables.keys().any(|key| scene.value(key).is_some())
    {
        return Err(format!("conflicting Jade rules for {owner:?}"));
    }
    // 装备回调结束后按显式站位同步面板排位。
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
