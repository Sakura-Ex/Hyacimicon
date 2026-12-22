use crate::model::*;

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &mut Team,
) -> Result<(), String> {
    let m = &mut scene.mechanics;
    let unit = &mut scene.allies[index];
    let owner = &unit.id;
    let enemies = scene.waves.iter().map(Vec::len).max().unwrap_or(0);
    let enemies = u32::try_from(enemies).map_err(|_| "enemy count exceeds u32")?;
    let kit = super::back(input, unit.max_energy, enemies)?;
    if m.ultimate_resources.contains_key(owner)
        || m.enemy_target_modifiers.contains_key(owner)
        || kit
            .modifiers
            .keys()
            .any(|k| m.modifier_definitions.contains_key(k) || m.status_rules.contains_key(k))
        || m.dynamic_values
            .get(owner)
            .is_some_and(|values| kit.variables.keys().any(|k| values.contains_key(k)))
    {
        return Err(format!("conflicting Ashveil rules for {owner:?}"));
    }
    let panel = &mut m.currency_wars[index];
    panel.front.base = kit.front;
    panel.back.base = kit.back;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.;
    m.automatic_allies.insert(owner.clone());
    m.enemy_target_modifiers
        .insert(owner.clone(), kit.priorities);
    m.dynamic_values
        .entry(owner.clone())
        .or_default()
        .extend(kit.variables);
    m.modifier_definitions.extend(kit.modifiers);
    m.triggers.extend(kit.triggers);
    unit.actions = kit.actions;
    Ok(())
}
