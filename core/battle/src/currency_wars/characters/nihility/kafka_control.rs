//! 4.7 S2 dfdfe3337，GridFightFrontSkill 1005029901–03 与 PC_Insert_Phase02。
use crate::{
    elements::Element,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};

pub(super) fn register(scene: &mut CharacterSetup<'_>, stars: u8) -> Result<(), String> {
    let (damage, detonation) = match stars {
        1 => (8., 4.),
        2 => (10., 5.),
        3 => (80., 10.),
        _ => return Err("Kafka control requires 1 to 3 stars".into()),
    };
    let states = [
        (KAFKA_MIND_CONTROL, StatusKind::Control),
        (KAFKA_MIND_BOMB, StatusKind::Debuff),
    ];
    for (id, kind) in states {
        scene
            .register_modifier(
                id,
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
                Some(StatusRule {
                    kind,
                    dispellable: true,
                    chance: None,
                }),
            )
            .map_err(|_| "conflicting mind control rules")?;
    }
    scene.register_mind_control(
        KAFKA_MIND_CONTROL,
        KAFKA_MIND_BOMB,
        Action {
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
    )
}
