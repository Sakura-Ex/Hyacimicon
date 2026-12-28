//! 普通攻击、两种强化普攻和全队治疗。
use super::*;
use Target::{AllEnemies, ContextTarget};

const FRONT: TargetArea = TargetArea::Row(BattleRow::Front);

fn action(key: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: key.into(),
        kind,
        energy_gain,
        energy_cost: 0.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

fn strike(effects: &mut Vec<Effect>, b: &CharacterBuild, target: Target, ratio: f64, stance: f64) {
    effects.push(Effect::ElementalDamage {
        scale: Scale::Defense,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    });
    if let Some(profile) = b.break_damage {
        effects.push(attack_toughness(Element::Ice, target, stance, profile));
    }
}

fn heal(effects: &mut Vec<Effect>, kit: &Kit, ratio: f64, flat: f64) {
    let restore = || Effect::Heal {
        scale: Scale::Defense,
        ratio,
        flat,
        target: ContextTarget,
    };
    let cleanse = || {
        each(
            FRONT,
            vec![Effect::DispelLatest {
                target: ContextTarget,
                kind: StatusKind::Debuff,
            }],
        )
    };
    if !kit.back && kit.cleanse {
        effects.push(cleanse());
    }
    effects.push(each(FRONT, vec![restore()]));
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: FRONT,
            count: Some(1),
            order: TargetOrder::LowestHpRatio,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![restore()],
    });
    if kit.back {
        effects.push(cleanse());
    }
}

fn skill(kit: &Kit) -> Action {
    let p = &kit.p;
    let mut effects = vec![Effect::GainBanger {
        amount: p.skill_banger,
    }];
    heal(&mut effects, kit, p.skill_heal, p.skill_heal_flat);
    let mut skill = action(SKILL, ActionKind::Skill, p.skill_energy, effects);
    skill.sp_cost = p.skill_sp_cost;
    skill
}

fn enhanced(b: &CharacterBuild, kit: &Kit, elation: bool) -> Action {
    let p = &kit.p;
    let (key, ratio, stance, healing, flat, energy, sp) = if elation {
        (
            ELATION_BASIC,
            p.elation_basic,
            p.elation_basic_stance,
            p.elation_basic_heal,
            p.elation_basic_heal_flat,
            p.elation_basic_energy,
            p.elation_basic_sp_gain,
        )
    } else {
        (
            ENHANCED,
            p.enhanced,
            p.enhanced_stance,
            p.enhanced_heal,
            p.enhanced_heal_flat,
            p.enhanced_energy,
            p.enhanced_sp_gain,
        )
    };
    let mut effects = Vec::new();
    if !kit.back {
        effects.push(CHARGES.set(Expr::Subtract {
            left: CHARGES.read().into(),
            right: n(1.).into(),
        }));
    }
    strike(&mut effects, b, AllEnemies, ratio, stance);
    if kit.back {
        effects.push(Effect::GainBanger {
            amount: kit.basic_banger,
        });
    }
    if elation {
        effects.push(when(
            Condition::HasBanger,
            vec![Effect::ElationDamage {
                element: Element::Ice,
                ratio: p.elation_basic_bonus,
                target: AllEnemies,
            }],
        ));
    }
    if kit.rank >= 6 {
        effects.push(super::damage::model_hit(bonus::E6_MODEL_ELATION, kit.back));
    }
    heal(&mut effects, kit, healing, flat);
    if kit.back {
        effects.push(Effect::RegenerateEnergy {
            amount: n(energy),
            target: Target::SelfUnit,
        });
    }
    effects.push(Effect::AttackFinish);
    let energy_gain = if kit.back { 0. } else { energy };
    let mut attack = action(key, ActionKind::Basic, energy_gain, effects);
    attack.sp_gain = sp;
    attack
}

/// 登记普攻、战技、终结技、学习期间可用的强化普攻和欢愉技。后台沿用欢愉模特儿的强化普攻。
pub(super) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, team: &Team, kit: &Kit) {
    let next_attack = if kit.back {
        grant(NEXT_ATTACK, Target::TeamAuraRecipients)
    } else {
        each(FRONT, vec![grant(NEXT_ATTACK, ContextTarget)])
    };
    let mut actions = vec![
        learning::ultimate(kit, scene.owner(), team),
        action(
            ELATION,
            ActionKind::Elation,
            kit.p.elation_energy,
            vec![next_attack],
        ),
    ];
    if !kit.back {
        actions.push(skill(kit));
        actions.push(generated_segments::basic(b));
        actions.push(enhanced(b, kit, false));
    }
    actions.push(enhanced(b, kit, true));
    scene.set_actions(actions);
}
