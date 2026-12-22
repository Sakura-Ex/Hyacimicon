use crate::currency_wars::characters::nihility::kafka as wars;
use crate::model::*;

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    registration: &CharacterRegistration,
    _: &mut Team,
) -> Result<(), String> {
    let replacement = match registration.form {
        CharacterForm::Base => None,
        CharacterForm::FrontReplacement => Some(wars::front(input.stars)?),
        _ => return Err("unsupported Kafka form".into()),
    };
    let unit = &mut scene.allies[index];
    let owner = &unit.id;
    let kit = super::build(input, replacement.map(|front| front.talent));
    let m = &mut scene.mechanics;
    if m.ultimate_resources.contains_key(owner)
        || m.dynamic_values
            .get(owner)
            .is_some_and(|values| values.contains_key(KAFKA_CHARGE))
        || kit
            .modifiers
            .keys()
            .any(|id| m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id))
    {
        return Err(format!("conflicting Kafka rules for {owner:?}"));
    }
    if let Some(front) = replacement {
        let panel = m
            .currency_wars
            .get_mut(index)
            .ok_or("missing Kafka panel")?;
        panel.front.base = front.strength;
        panel.base_correction = front.correction;
        panel.correction_per_eidolon = 0.1;
    }
    m.dynamic_values
        .entry(owner.clone())
        .or_default()
        .insert(KAFKA_CHARGE.into(), 2.);
    m.modifier_definitions.extend(kit.modifiers);
    m.status_rules.extend(kit.statuses);
    m.triggers.extend(kit.triggers);
    unit.actions = kit.actions;
    if replacement.is_some() {
        scene.install_kafka_control(index, input.stars)?;
    }
    Ok(())
}
