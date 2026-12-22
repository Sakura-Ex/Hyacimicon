//! Avatar_Xueyi_00_ComplexSkillAI 的 WeakAndNotBreak 和 Ultra_Xueyi_NotBreak。
//! 自动选人读取标记，手动指定的主目标优先。S2 的独立 AI 表为空。
use super::{area, *};

const WEAK: &str = "xueyi.prefer_quantum";
const INTACT: &str = "xueyi.prefer_unbroken";

fn mark(id: &str, condition: Condition) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![Effect::AddModifier {
            id: id.into(),
            stacks: n(1.),
            target: ContextTarget,
        }],
        else_effects: vec![Effect::RemoveModifier {
            id: id.into(),
            from_any_source: false,
            target: ContextTarget,
        }],
    }
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let prefer_weak = input.break_damage.is_some() || scene.has_natural_weaknesses();
    let intact = Condition::Not {
        condition: Box::new(Condition::ToughnessBroken {
            target: ContextTarget,
        }),
    };
    let mut checks = vec![mark(INTACT, intact.clone())];
    if prefer_weak {
        checks.push(mark(
            WEAK,
            Condition::All {
                conditions: vec![
                    intact,
                    Condition::ContextTargetHasWeakness {
                        element: Element::Quantum,
                    },
                ],
            },
        ));
    }
    for id in [INTACT, WEAK] {
        scene
            .register_modifier(
                id,
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: vec![],
                    burn_ratio: None,
                },
                None,
            )
            .map_err(|id| format!("conflicting Xueyi target marker {id:?}"))?;
    }
    if scene.has_enemy_targets() {
        return Err(format!(
            "conflicting Xueyi target rules for {:?}",
            scene.owner()
        ));
    }
    scene.prefer_enemy("xueyi.ultimate", INTACT);
    if prefer_weak {
        scene.prefer_enemy("xueyi.basic", WEAK);
        scene.prefer_enemy("xueyi.skill", WEAK);
    }
    let refresh = area(TargetArea::All, checks);
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::TurnStart,
        BattleEvent::ActionEnd,
        BattleEvent::Revive,
    ] {
        scene.add_trigger(Trigger {
            owner: scene.owner().to_owned(),
            subject: None,
            event,
            action: None,
            uses: 0,
            effects: vec![refresh.clone()],
            expires_on: None,
            duration: 0,
        });
    }
    Ok(())
}
