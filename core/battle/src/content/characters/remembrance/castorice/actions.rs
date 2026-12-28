//! 遐蝶的主动技能、连携和秘技开场。动作可用性由遗世冥域统一切换。
mod generated_ai;
use super::*;
use crate::{content::characters::attack_toughness, elements::DamageElement};

/// 量子攻击按遐蝶生命上限计算，削韧随每段伤害分配。
fn hit(b: &CharacterBuild, target: Target, ratio: f64, stance: f64, linked: bool) -> Vec<Effect> {
    let damage = |factor| Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio * factor),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    };
    let mut effects = vec![if linked && b.eidolons >= 1 {
        rank_one(damage)
    } else {
        damage(1.)
    }];
    if let Some(profile) = b.break_damage {
        effects.push(attack_toughness(Element::Quantum, target, stance, profile));
    }
    effects
}

/// 按当前生命逐个扣除，最低保留一点。只排除本人召唤的死龙。
fn consume(ratio: f64) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects: vec![when(
            not(has(DRAGON, ContextTarget)),
            vec![Effect::ConsumeHp {
                target: ContextTarget,
                cost: HpCost::Current { ratio },
                minimum_hp: 1.,
            }],
        )],
    }
}

fn action(key: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: key.into(),
        kind,
        sp_cost: 0,
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 普攻分两段，普通战技攻击主目标和相邻格。连携分别由主人与死龙结算攻击实例。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
    id: UnitId,
) -> Result<(), String> {
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let ratio = 0.2 + 0.05 * f64::from(level);
    let basic = [0.2, 0.8]
        .into_iter()
        .flat_map(|part| hit(b, Target::AbilityTarget, ratio * part, 10. * part, false))
        .collect();
    let mut skill = vec![consume(kit.cost[0])];
    skill.extend(hit(b, Target::AbilityTarget, kit.skill[0], 20., false));
    skill.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, kit.skill[1], 10., false),
    });
    let mut linked = vec![consume(kit.cost[1])];
    if b.eidolons >= 2 {
        linked.push(talent::gain(REFUND.read()));
        linked.push(REFUND.set(n(0.)));
    }
    linked.extend([
        Effect::AttackInstance {
            effects: vec![Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: hit(b, ContextTarget, kit.linked[0], 10., true),
            }],
        },
        Effect::LinkedAttackInstance {
            memosprite: id,
            effects: dragon::linked(b, kit.linked[1]),
        },
    ]);
    let mut ultimate = blessing::snapshot(NEWBUD.read(), n(kit.maximum));
    ultimate.extend([NEWBUD.set(n(0.)), Effect::SummonMemosprite { id }]);
    scene.set_actions(vec![
        action(SKILL, ActionKind::Skill, skill),
        action(ENHANCED, ActionKind::Skill, linked),
        action(BASIC, ActionKind::Basic, basic),
        action(ULTIMATE, ActionKind::Ultimate, ultimate),
    ]);
    for (key, active) in [(SKILL, false), (ENHANCED, true), (ULTIMATE, false)] {
        if !scene.require_action_modifier(key.name(), FIELD.name(), active) {
            return Err(format!(
                "duplicate Castorice action requirement {}",
                key.name()
            ));
        }
    }
    // ComplexSkillAI 的单攻、弱点击破、邻位权重。剩余部分为固定基础分。
    generated_ai::install(scene, BASIC, SKILL, ENHANCED, Element::Quantum);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    for key in [SKILL, ENHANCED] {
        scene.register_blast(
            key,
            Element::Quantum,
            generated_ai::SKILL_WEIGHTS,
            false,
            SingleAttackScoring::Health,
        );
        scene.auto_blast_attack(
            key,
            AutoBlastAttack {
                attack: BASIC.into(),
                precheck: None,
                by_sp: vec![0.],
            },
        );
    }
    let initiates = team.input.initiator.is_none_or(|owner| owner == b.owner);
    if (b.technique || b.technique_uses > 0) && initiates {
        scene.add_opening(
            priority::EnterBattle::CreateMemosprite,
            vec![Effect::SummonMemospriteAtHp { id, fraction: 0.5 }],
        );
        scene.add_opening(priority::EnterBattle::EarlyBuff, vec![consume(0.4)]);
    } else {
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![talent::gain(n(kit.maximum * 0.3))],
        );
    }
    Ok(())
}
