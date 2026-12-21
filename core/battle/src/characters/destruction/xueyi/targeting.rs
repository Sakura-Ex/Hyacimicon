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

pub(super) fn install(m: &mut Mechanics, input: &CharacterBuild) -> Result<(), String> {
    let mut priorities =
        std::collections::BTreeMap::from([("xueyi.ultimate".into(), INTACT.into())]);
    let intact = Condition::Not {
        condition: Box::new(Condition::ToughnessBroken {
            target: ContextTarget,
        }),
    };
    let mut checks = vec![mark(INTACT, intact.clone())];
    if input.break_damage.is_some() || !m.natural_weaknesses.is_empty() {
        priorities.insert("xueyi.basic".into(), WEAK.into());
        priorities.insert("xueyi.skill".into(), WEAK.into());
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
        if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
            return Err(format!("conflicting Xueyi target marker {id:?}"));
        }
        m.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![],
                burn_ratio: None,
            },
        );
    }
    if m.enemy_target_modifiers.contains_key(&input.owner) {
        return Err(format!(
            "conflicting Xueyi target rules for {:?}",
            input.owner
        ));
    }
    m.enemy_target_modifiers
        .insert(input.owner.clone(), priorities);
    let refresh = area(TargetArea::All, checks);
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::TurnStart,
        BattleEvent::ActionEnd,
        BattleEvent::Revive,
    ] {
        m.triggers.push(Trigger {
            owner: input.owner.clone(),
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
