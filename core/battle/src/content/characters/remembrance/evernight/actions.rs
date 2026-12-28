//! 构造长夜月和长夜的动作。伤害取施放者的生命上限，忆质和充能由主人保管。

use super::*;

fn hit(
    target: Target,
    ratio: Expr,
    attack_type: AttackType,
    amount: f64,
    damage: Option<BreakDamage>,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element: Element::Ice,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain,
        effects,
    }
}

fn basic(b: &CharacterBuild, p: Params) -> Action {
    let mut effects = vec![revoke(LAST_TARGET), grant(LAST_TARGET, AbilityTarget)];
    effects.extend(hit(
        AbilityTarget,
        n(p.basic),
        AttackType::Direct,
        p.basic_break,
        b.break_damage,
    ));
    let mut basic = action(BASIC, ActionKind::Basic, p.basic_energy, effects);
    basic.sp_gain = p.basic_sp;
    basic
}

fn skill(b: &CharacterBuild, t: &Tuning, id: UnitId, refresh: bool, buffs: &[Effect]) -> Action {
    let mut effects = vec![Effect::ConsumeHp {
        cost: HpCost::Current {
            ratio: t.p.skill_cost,
        },
        minimum_hp: 1.,
        target: SelfUnit,
    }];
    if !refresh {
        effects.push(Effect::SummonMemosprite { id });
    }
    effects.extend(memoria::gain(b, t, n(t.p.skill_gain)));
    effects.push(when(
        has(DARKEST, SelfUnit),
        memoria::gain(b, t, n(t.p.dark_gain)),
    ));
    if refresh {
        effects.push(Effect::DynamicHeal {
            target: OwnedMemosprite,
            amount: mul(hp(OwnedMemosprite), n(t.p.restore)),
        });
    }
    effects.extend_from_slice(buffs);
    action(
        if refresh { REFRESH } else { SKILL },
        ActionKind::Skill,
        t.p.skill_energy,
        effects,
    )
}

fn ultimate(b: &CharacterBuild, p: Params, id: UnitId) -> Action {
    let mut effects = vec![Effect::SummonMemosprite { id }];
    effects.extend(aura::darkest());
    let charges = p.charges
        + if b.eidolons >= 2 {
            bonus::E2_CHARGES
        } else {
            0.
        };
    effects.push(Effect::AddModifier {
        target: SelfUnit,
        id: CHARGE.into(),
        stacks: add(memoria::charges(), n(charges)),
    });
    effects.push(Effect::LinkedAttackInstance {
        memosprite: id,
        effects: vec![each(
            TargetSide::Opposing,
            TargetArea::All,
            hit(
                ContextTarget,
                n(p.ultimate),
                AttackType::Ultimate,
                p.ultimate_break,
                b.break_damage,
            ),
        )],
    });
    let mut ultimate = action(ULTIMATE, ActionKind::Ultimate, p.ultimate_energy, effects);
    ultimate.energy_cost = p.ultimate_cost;
    ultimate
}

fn owner_value(key: VariableKey) -> Expr {
    Expr::TargetVariable {
        target: MemospriteOwner,
        key: key.into(),
        default: 0.,
    }
}

/// 普通忆灵技以出手前的忆质确定倍率，本次攻击获得的忆质留给后续动作。
fn normal(b: &CharacterBuild, t: &Tuning) -> Action {
    let ratio = add(
        n(t.p.normal),
        mul(owner_value(NORMAL_STEPS), n(t.p.normal_bonus)),
    );
    let mut effects = Vec::new();
    for part in [0.1, 0.1, 0.1, 0.1, 0.1, 0.5] {
        effects.push(Effect::AttackSegment {
            effects: hit(
                AbilityTarget,
                mul(ratio.clone(), n(part)),
                AttackType::Direct,
                t.p.normal_break * part,
                b.break_damage.filter(|_| t.back.is_none()),
            ),
        });
    }
    effects.push(Effect::AttackFinish);
    if t.back.is_none() {
        effects.push(Effect::RegenerateEnergy {
            target: MemospriteOwner,
            amount: n(t.p.normal_energy),
        });
    }
    action(NORMAL, ActionKind::Skill, 0., effects)
}

/// 强化忆灵技按本次消耗的忆质结算主目标和其他敌人。前台施放后让长夜离场，后台保留长夜。
fn burst(b: &CharacterBuild, t: &Tuning) -> Action {
    let strike = |target, ratio, index: usize| {
        hit(
            target,
            mul(owner_value(SPENT), n(ratio)),
            AttackType::Direct,
            t.p.burst_break[index] / 3.,
            b.break_damage.filter(|_| t.back.is_none()),
        )
    };
    let others = |condition| {
        each(
            TargetSide::Opposing,
            TargetArea::All,
            vec![when(condition, strike(ContextTarget, t.p.splash, 1))],
        )
    };
    let mut effects = Vec::new();
    if t.back.is_some() {
        let mut group = vec![
            grant(LAST_TARGET, ContextTarget),
            others(not(has(LAST_TARGET, ContextTarget))),
        ];
        group.extend(strike(ContextTarget, t.p.burst, 0));
        group.push(revoke(LAST_TARGET));
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                count: Some(1),
                order: TargetOrder::StrongestRandom,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: group,
        });
    } else {
        effects.push(others(not(at_least(
            Expr::TargetContext {
                field: TargetContextField::IsPrimary,
            },
            1.,
        ))));
        effects.extend(strike(AbilityTarget, t.p.burst, 0));
    }
    effects.push(Effect::AttackFinish);
    if t.back.is_none() {
        effects.push(Effect::RegenerateEnergy {
            target: MemospriteOwner,
            amount: n(t.p.burst_energy),
        });
        if b.traces.b1 {
            effects.push(Effect::SkillPoints { amount: n(1.) });
        }
        effects.push(Effect::ConsumeHp {
            cost: HpCost::Current { ratio: 1. },
            minimum_hp: 0.,
            target: SelfUnit,
        });
    }
    action(BURST, ActionKind::Skill, 0., effects)
}

/// 登记长夜的继承属性和选招约束。后台的强化技能通过额外回合请求执行。
fn sprite(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    t: &Tuning,
    id: UnitId,
) -> Result<(), String> {
    let mut stats = scene.unit().stats.clone();
    stats.speed = t.back.map_or(t.p.speed, |back| stats.speed * back.speed);
    stats.taunt = 125.;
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
            t.p.hp_ratio
        } else {
            1.
        },
    })
    .collect();
    let position = BattlePosition::Line {
        row: if t.back.is_some() {
            BattleRow::Back
        } else {
            BattleRow::Front
        },
        slot: scene.next_memosprite_slot(),
    };
    let actions = vec![normal(b, t), burst(b, t)];
    let triggers = if t.back.is_some() {
        [scene.owner(), id]
            .into_iter()
            .map(|unit| Trigger {
                subject: Some(unit.into()),
                ..Trigger::new(
                    unit,
                    BattleEvent::HpLost,
                    vec![Effect::RestoreEventHp { fraction: 0.001 }],
                )
            })
            .collect()
    } else {
        vec![Trigger {
            subject: Some(id.into()),
            action: Some(BURST.into()),
            ..Trigger::new(id, BattleEvent::ActionEnd, vec![Effect::ForceDefeatSelf])
        }]
    };
    let mut sprite = scene.register_memosprite(id, stats, actions, position, rules, triggers)?;
    let base = BlastScoring {
        element: Element::Ice,
        single: SingleAttackScoring::Health,
        weights: [0; 3],
        prefer_lowest_hp: false,
    };
    if let Some(back) = t.back {
        sprite.inherit_base_speed(back.speed);
        sprite.set_automatic();
        sprite.request_only(BURST);
        sprite.auto_attack(
            NORMAL,
            BlastScoring {
                single: SingleAttackScoring::HealthWithLinkedTarget {
                    fixed: 100,
                    neighbors: [1, 50, 100],
                    marked: 0,
                    player_priority: false,
                },
                ..base
            },
        );
        sprite.prefer_weighted_blast(BURST, base);
    } else {
        for (key, ready) in [(NORMAL, false), (BURST, true)] {
            if !sprite.require_action_modifier(key.name(), READY.name(), ready) {
                return Err(format!("duplicate Evey action requirement {}", key.name()));
            }
        }
        sprite.prefer_enemy(NORMAL.name(), LAST_TARGET.name());
        sprite.auto_attack(
            NORMAL,
            BlastScoring {
                single: SingleAttackScoring::HealthWithLinkedTarget {
                    fixed: 100,
                    neighbors: [1, 50, 100],
                    marked: 5000,
                    player_priority: true,
                },
                ..base
            },
        );
        sprite.prefer_weighted_blast(
            BURST,
            BlastScoring {
                single: SingleAttackScoring::HealthWithNeighborFactor { strength: 200 },
                weights: [0, 40, 1],
                ..base
            },
        );
    }
    Ok(())
}

/// 前台根据长夜是否在场切换召唤和回复动作，两个阵位都需要登记忆灵。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    t: &Tuning,
    id: UnitId,
) -> Result<(), String> {
    if t.back.is_none() {
        let buffs = aura::moonlight(scene, team, b);
        scene.set_actions(vec![
            skill(b, t, id, false, &buffs),
            skill(b, t, id, true, &buffs),
            basic(b, t.p),
            ultimate(b, t.p, id),
        ]);
        for (key, active) in [(SKILL, false), (REFRESH, true)] {
            if !scene.require_action_modifier(key.name(), PRESENT.name(), active) {
                return Err(format!(
                    "duplicate Evernight action requirement {}",
                    key.name()
                ));
            }
        }
        scene.auto_precheck(&[SKILL, REFRESH], &[BASIC], false);
        scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAfterHeal);
        // 单攻与弱点击破的相对权重为 1 : 0.3，同时缩半保持选敌顺序。
        scene.prefer_common_attack(BASIC, Element::Ice, [50, 15], false);
        if b.technique || b.technique_uses > 0 {
            let mut effects = memoria::gain(b, t, n(t.p.technique_gain));
            effects.extend(buffs);
            scene.add_opening(priority::EnterBattle::CharacterBuff, effects);
        }
    } else {
        scene.set_actions(vec![]);
    }
    sprite(scene, b, t, id)?;
    let summon = vec![Effect::SummonMemosprite { id }];
    if t.back.is_some() {
        scene.add_opening(
            priority::EnterBattle::GlobalBuff,
            vec![Effect::SetHpFraction {
                target: SelfUnit,
                fraction: 1.,
            }],
        );
        scene.add_wave_opening(priority::EnterBattle::CreateMemosprite, summon);
    } else {
        scene.add_opening(priority::EnterBattle::CreateMemosprite, summon);
    }
    listen(
        scene,
        BattleEvent::Revive,
        Some(scene.owner()),
        None,
        vec![Effect::SummonMemosprite { id }],
    );
    Ok(())
}
