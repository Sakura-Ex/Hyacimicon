//! Avatar_Xueyi_00_ComplexSkillAI 的 WeakAndNotBreak 和 Ultra_Xueyi_NotBreak。
//! 自动选人读取标记，手动指定的主目标优先。S2 的独立 AI 表为空。
use super::{area, *};

const WEAK: ModifierKey = ModifierKey::new("xueyi.prefer_quantum");
const INTACT: ModifierKey = ModifierKey::new("xueyi.prefer_unbroken");

fn mark(id: ModifierKey, condition: Condition) -> Effect {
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

/// 本体按预检分比较普攻和战技。自动选敌优先读取未击破标记。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    skill: &Action,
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
                id.name(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: vec![],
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
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
    scene.prefer_enemy(ULTIMATE.name(), INTACT.name());
    scene.prefer_common_attack(BASIC, Element::Quantum, [40, 30], false);
    scene.score_enemy_attack(
        skill,
        Element::Quantum,
        [10, 0, 50],
        SingleAttackScoring::Health,
    );
    // 普攻固定 30 分。战技固定 20 分，通用评分按剩余权重补了 40 分，
    // 因此各档战技点加分乘 0.2 后再扣 20 分。
    scene.auto_blast_attack(
        SKILL,
        AutoBlastAttack {
            precheck: None,
            attack: BASIC.into(),
            by_sp: vec![-20., -10., 0., 20., 80.],
        },
    );
    if prefer_weak {
        scene.prefer_enemy(BASIC.name(), WEAK.name());
        scene.prefer_enemy(SKILL.name(), WEAK.name());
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
            owner: scene.owner().into(),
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
