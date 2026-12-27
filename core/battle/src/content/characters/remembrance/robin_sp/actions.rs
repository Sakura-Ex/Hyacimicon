//! 注册角色与乐手的动作。终结技将行动提前、回能和嘉宾身份交给同一位队友。
mod generated_ai;
use super::*;

fn hit(b: &CharacterBuild, target: Target, ratio: f64, toughness: bool) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| toughness) {
        effects.push(Effect::ElementalToughness {
            amount: 10.,
            element: Element::Wind,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

/// 乐手先完成群攻，再按一魂记录结算最高生命目标的真实伤害，最后为主人回能。
fn band(b: &CharacterBuild, t: &Tuning) -> Action {
    let ratio = t.damage * if b.eidolons >= 6 { 2. } else { 1. };
    let mut effects = hit(b, Target::AllEnemies, ratio, !t.back);
    if b.eidolons > 0 {
        let read = |key: VariableKey| Expr::TargetVariable {
            target: MemospriteOwner,
            key: key.into(),
            default: 0.,
        };
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::HighestHp,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![
                Effect::TrueDamage {
                    target: ContextTarget,
                    amount: mul(read(RECORD), add(n(0.11), mul(read(MOOD), n(0.001)))),
                },
                Effect::SetDynamicValue {
                    target: MemospriteOwner,
                    key: RECORD.into(),
                    value: mul(RECORD.read(), n(0.5)),
                },
            ],
        });
    }
    effects.push(Effect::AttackFinish);
    effects.push(Effect::RegenerateEnergy {
        target: MemospriteOwner,
        amount: n(20.),
    });
    Action {
        id: BAND.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

fn sprite(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    t: &Tuning,
    id: UnitId,
) -> Result<(), String> {
    let mut stats = scene.unit().stats.clone();
    stats.speed = t.sprite_speed;
    stats.taunt = 100.;
    stats.max_hp = 0.;
    stats.attack = 0.;
    stats.defense = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.damage_bonus = 0.;
    stats.healing_bonus = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;
    let rules = [
        InheritedStat::MaxHp,
        InheritedStat::Attack,
        InheritedStat::Defense,
        InheritedStat::CritRate,
        InheritedStat::CritDamage,
        InheritedStat::DamageBonus,
        InheritedStat::HealingBonus,
        InheritedStat::DefenseIgnore,
        InheritedStat::ResistancePenetration,
        InheritedStat::BreakEffect,
    ]
    .into_iter()
    .map(|stat| MemospriteInheritance {
        stat,
        mode: InheritanceMode::Dynamic,
        ratio: if stat == InheritedStat::MaxHp {
            0.7
        } else {
            1.
        },
    })
    .collect();
    let position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: scene.next_memosprite_slot(),
    };
    let mut sprite =
        scene.register_memosprite(id, stats, vec![band(b, t)], position, rules, vec![])?;
    if !t.back {
        sprite.inherit_base_speed(1.8);
    }
    sprite.set_automatic();
    Ok(())
}

fn skill(b: &CharacterBuild, t: &Tuning, id: UnitId) -> Action {
    let mut repeat = vec![Effect::Dispel {
        kind: StatusKind::Control,
        count: None,
        target: OwnedMemosprite,
    }];
    repeat.extend(fever::skill_gain(b, t));
    repeat.push(Effect::DynamicHeal {
        target: OwnedMemosprite,
        amount: mul(
            Expr::TargetHealth {
                target: OwnedMemosprite,
                field: TargetHealthField::MaxHp,
            },
            n(t.healing),
        ),
    });
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!t.back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: vec![branch(
            at_least(MEMBERS, 1.),
            repeat,
            vec![Effect::SummonMemosprite { id }],
        )],
    }
}

fn ultimate(t: &Tuning) -> Action {
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects: vec![
            Effect::Advance {
                fraction: 1.,
                target: AbilityTarget,
            },
            Effect::DynamicEnergy {
                amount: mul(
                    Expr::TargetMaxEnergy {
                        target: AbilityTarget,
                    },
                    n(t.energy),
                ),
                target: AbilityTarget,
            },
            grant(GUEST, AbilityTarget),
        ],
    }
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    t: &Tuning,
    id: UnitId,
) -> Result<(), String> {
    sprite(scene, b, t, id)?;
    let mut list = vec![skill(b, t, id)];
    if !t.back {
        let ratio = 0.05 * f64::from(4 + b.levels.basic + u8::from(b.eidolons >= 5));
        let mut effects = hit(b, AbilityTarget, ratio, true);
        effects.push(Effect::AttackFinish);
        list.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects,
        });
        generated_ai::install(scene, BASIC, SKILL);
        scene.register_blast(
            BASIC,
            Element::Wind,
            generated_ai::BASIC_WEIGHTS,
            false,
            SingleAttackScoring::HealthWithBase {
                fixed: generated_ai::BASIC_FIXED,
            },
        );
    } else {
        scene.auto_precheck(&[], &[], true);
    }
    let mut ult = ultimate(t);
    if b.eidolons >= 6 {
        ult.effects.push(grant(AI_LOCK, AbilityTarget));
    }
    list.push(ult);
    let weights = scene
        .participants()
        .map(|(_, u)| {
            let score = team.input.scores.get(&u.id).copied().unwrap_or_default();
            (
                u.id,
                if t.wars {
                    score.carry_weight
                } else {
                    score.damage_carry
                },
            )
        })
        .collect();
    scene.target_other_character(ULTIMATE, t.wars);
    scene.set_ally_preference(ULTIMATE, weights, None);
    let draw = team.carry_weights(|id| id != b.owner);
    if draw.values().any(|w| *w > 0.) {
        scene.set_ally_random_bonus(ULTIMATE, draw, generated_ai::BONUS)?;
    }
    scene.auto_charge_advance(
        ULTIMATE,
        t.wars,
        (b.eidolons >= 6 && !t.back).then_some(AI_LOCK),
    );
    if t.back && b.eidolons >= 6 {
        scene.ally_score_modifier(ULTIMATE, AI_LOCK, 0., generated_ai::LOCK_RATE);
    }
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.set_actions(list);
    Ok(())
}
