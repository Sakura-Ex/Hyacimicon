//! 按模特儿或实际攻击者的属性结算欢愉伤害。
use super::*;
use Target::{AllEnemies, ContextTarget, EventSource};

/// 读取当前模特儿的面板，对敌方全体结算一次冰属性欢愉伤害。
pub(super) fn model_hit(ratio: f64, additional: bool) -> Effect {
    each(
        TargetArea::AllIncludingUnselectable,
        vec![when(
            has(MODEL, ContextTarget),
            vec![Effect::ElationDamageBy {
                source: ContextTarget,
                element: Element::Ice,
                ratio,
                target: AllEnemies,
                additional,
            }],
        )],
    )
}

fn next_attack(scene: &mut CharacterSetup<'_>, id: UnitId, element: Element, ratio: f64) {
    listen(
        scene,
        BattleEvent::AfterAttack,
        Some(id),
        vec![when(
            all(vec![
                Condition::TeamAttackHitEnemy,
                has(NEXT_ATTACK, EventSource),
            ]),
            vec![
                remove(NEXT_ATTACK, EventSource),
                Effect::ElationDamageBy {
                    source: EventSource,
                    element,
                    ratio,
                    target: AllEnemies,
                    additional: true,
                },
            ],
        )],
    );
}

/// 将模特儿附伤绑定到学习状态，并为各队员及其忆灵登记下次攻击的属性和倍率。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    let p = &kit.p;
    let listener = if kit.back {
        DEEP_LEARNING
    } else {
        MODEL_BONUS_DAMAGE
    };
    scene.add_modifier_trigger(
        listener.name(),
        ModifierTrigger {
            event: BattleEvent::AfterAttack,
            effects: vec![when(
                Condition::TeamAttackHitEnemy,
                vec![model_hit(p.model_elation, true)],
            )],
        },
    )?;
    let ratio = match kit.elation_members.len() {
        0 | 1 => p.elation_one,
        2 => p.elation_two,
        3 => p.elation_three,
        _ => p.elation_four_plus,
    } * if kit.rank >= 4 {
        1. + bonus::E4_ELATION_MULTIPLIER_BONUS
    } else {
        1.
    };
    let sources: Vec<_> = scene
        .participants()
        .filter_map(|(_, ally)| {
            let element = team.elements.get(&ally.id).copied().or_else(|| {
                let profile = scene.element_profile(ally.id)?;
                if profile.damage_bonus.len() == 1 {
                    profile.damage_bonus.keys().next().copied()
                } else {
                    None
                }
            })?;
            Some((ally.id, element))
        })
        .collect();
    for (id, element) in sources {
        if !team.elements.contains_key(&id) {
            scene.prepare_element(element);
        }
        next_attack(scene, id, element, ratio);
        if team.paths.get(&id) == Some(&CharacterPath::Remembrance) {
            next_attack(scene, scene.memosprite_id(id), element, ratio);
        }
    }
    Ok(())
}
