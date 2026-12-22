//! 4.7 S2 130802。GridFightRoleStar、GridFightFrontSkill 与 SkillPC01/02。
use crate::{
    characters::nihility::acheron as base,
    expression::Expression,
    model::*,
    modifiers::{ModifierDefinition, StackMode},
};
use Target::ContextTarget;

const EXECUTED: &str = "cw/acheron/kill_line_used";

// Skill31 至 Skill34 的 OnAfterHit 逐目标判定。固定伤害本身不再触发五月雨。
fn samidare(stars: u8, probability: f64) -> Effect {
    let roll = Effect::Chance {
        chance: Chance::Fixed(probability),
        target: ContextTarget,
        effects: vec![
            Effect::AddModifier {
                id: EXECUTED.into(),
                target: ContextTarget,
                stacks: Expression::Constant { value: 1. },
            },
            Effect::FixedDamage {
                target: ContextTarget,
            },
        ],
    };
    let mut conditions = vec![Condition::Not {
        condition: Box::new(Condition::HasModifier {
            id: EXECUTED.into(),
            target: ContextTarget,
        }),
    }];
    // 品级限制取图鉴 130802 五月雨。三星起精英与首领也参与判定。
    if stars < 3 {
        conditions.push(Condition::IsNormalEnemy {
            target: ContextTarget,
        });
    }
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects: vec![roll],
        else_effects: vec![],
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    // 紫电断空的 20% / 50% / 80% 已计入四费基础强度 175 / 280 / 500。
    let (strength, probability) = match input.stars {
        1 => (210., 0.08),
        2 => (420., 0.12),
        3 => (900., 0.20),
        _ => return Err("Acheron requires 1 to 3 stars".into()),
    };
    let on_damage = [samidare(input.stars, probability)];
    base::install_with_rules(scene, index, input, reg, team, &on_damage, true)?;

    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Acheron panel")?;
    panel.front.base = strength;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.;

    if m.modifier_definitions.contains_key(EXECUTED) || m.status_rules.contains_key(EXECUTED) {
        return Err(format!("conflicting Acheron modifier {EXECUTED}"));
    }
    m.modifier_definitions.insert(
        EXECUTED.into(),
        ModifierDefinition {
            properties: vec![],
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
        },
    );
    m.triggers.push(Trigger {
        owner: input.owner.clone(),
        event: BattleEvent::EnemyPhaseChanged,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::RemoveModifier {
            id: EXECUTED.into(),
            target: Target::EventTarget,
            from_any_source: false,
        }],
    });
    Ok(())
}
