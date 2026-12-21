//! 卡芙卡的统一组装入口。基础与货币战争形态共用账号养成和触电状态。
use super::*;
use crate::characters::nihility::kafka;
use crate::currency_wars::characters::nihility::kafka as wars;

pub const KAFKA_BASIC: &str = "kafka.basic";
pub const KAFKA_SKILL: &str = "kafka.skill";
pub const KAFKA_ULTIMATE: &str = "kafka.ultimate";
pub const KAFKA_FOLLOW_UP: &str = "kafka.follow_up";
pub const KAFKA_SHOCK: &str = "kafka.shock";
pub const KAFKA_CHARGE: &str = "kafka.charge";
pub const KAFKA_DOT_VULNERABILITY: &str = "kafka.dot_vulnerability";
pub const KAFKA_TEAM: &str = "kafka.team";
pub const KAFKA_MIND_CONTROL: &str = "kafka.mind_control";
pub const KAFKA_MIND_BOMB: &str = "kafka.mind_bomb";

impl Scenario {
    pub(super) fn lineup_kafka(
        &mut self,
        index: usize,
        input: &CharacterBuild,
        registration: &CharacterRegistration,
        _: &mut lineup::Team,
    ) -> Result<(), String> {
        let replacement = match registration.form {
            CharacterForm::Base => None,
            CharacterForm::FrontReplacement => Some(wars::front(input.stars)?),
            _ => return Err("unsupported Kafka form".into()),
        };
        let unit = &mut self.allies[index];
        let owner = &unit.id;
        let kit = kafka::build(input, replacement.map(|front| front.talent));
        let m = &mut self.mechanics;
        if m.ultimate_resources.contains_key(owner)
            || m.dynamic_values
                .get(owner)
                .is_some_and(|values| values.contains_key(KAFKA_CHARGE))
            || kit.modifiers.keys().any(|id| {
                m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id)
            })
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
            self.install_kafka_control(index, input.stars)?;
        }
        Ok(())
    }
}
