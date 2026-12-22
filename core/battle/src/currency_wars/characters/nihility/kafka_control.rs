//! 4.7 S2 dfdfe3337，GridFightFrontSkill 1005029901–03 与 PC_Insert_Phase02。
use crate::{
    elements::Element,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};

impl CharacterSetup<'_> {
    pub(crate) fn install_kafka_control(&mut self, index: usize, stars: u8) -> Result<(), String> {
        let (damage, detonation) = match stars {
            1 => (8., 4.),
            2 => (10., 5.),
            3 => (80., 10.),
            _ => return Err("Kafka control requires 1 to 3 stars".into()),
        };
        let rules = &mut *self.mechanics;
        let states = [
            (KAFKA_MIND_CONTROL, StatusKind::Control),
            (KAFKA_MIND_BOMB, StatusKind::Debuff),
        ];
        if rules.mind_control.is_some()
            || states.iter().any(|(id, _)| {
                rules.modifier_definitions.contains_key(*id) || rules.status_rules.contains_key(*id)
            })
        {
            return Err("conflicting mind control rules".into());
        }
        for (id, kind) in states {
            rules.modifier_definitions.insert(
                id.into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceGlobal,
                    max_stacks: 1,
                    lifetime: Some(Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks: 2,
                    }),
                    properties: vec![],
                    burn_ratio: None,
                },
            );
            rules.status_rules.insert(
                id.into(),
                StatusRule {
                    kind,
                    dispellable: true,
                    chance: None,
                },
            );
        }
        rules.mind_control = Some(MindControl {
            owner: self.allies[index].id.clone(),
            mutual: KAFKA_MIND_CONTROL.into(),
            self_harm: KAFKA_MIND_BOMB.into(),
            action: Action {
                id: KAFKA_MIND_CONTROL.into(),
                kind: ActionKind::Basic,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.,
                energy_gain: 0.,
                effects: vec![
                    Effect::InstantDot {
                        element: Element::Thunder,
                        ratio: damage,
                        target: Target::AbilityTarget,
                    },
                    Effect::Detonate {
                        ratio: detonation,
                        element: None,
                        target: Target::AbilityTarget,
                    },
                ],
            },
        });
        Ok(())
    }
}
