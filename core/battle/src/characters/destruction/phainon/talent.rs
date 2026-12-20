use super::*;

fn modifiers(m: &mut Mechanics, b: &CharacterBuild) -> Result<(), String> {
    let talent = growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
    let mut form = vec![
        (Property::AttackAddedRatio, 0.4 * talent),
        (Property::MaxHpRatio, 1.35 * talent),
    ];
    if b.eidolons >= 2 {
        form.push((
            Property::ElementResistancePenetration(Element::Physical),
            0.2,
        ));
    }
    let mut definitions = vec![
        (FORM, form, None, 1),
        (SPEED, vec![(Property::SpeedAddedRatio, 0.15)], Some(1), 1),
        (GUARD, vec![(Property::DamageReduction, 0.75)], None, 1),
        (
            CRIT,
            vec![(Property::CritDamage, 0.15 * talent)],
            Some(3),
            1,
        ),
    ];
    if b.eidolons >= 1 {
        definitions.push((E1, vec![(Property::CritDamage, 0.5)], Some(3), 1));
    }
    if b.traces.b2 {
        definitions.push((B2, vec![(Property::DamageBonus, 0.45)], Some(4), 1));
    }
    if b.traces.b3 {
        definitions.push((B3, vec![(Property::AttackAddedRatio, 0.5)], None, 2));
    }
    for (id, properties, turns, max_stacks) in definitions {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Phainon modifier {id:?}"));
        }
        m.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks,
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties: properties
                    .into_iter()
                    .map(|(property, value)| PropertyChange {
                        property,
                        value: n(value),
                    })
                    .collect(),
                burn_ratio: None,
            },
        );
    }
    Ok(())
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn recipient() -> Condition {
    Condition::EventFlag {
        flag: EventFlag::TargetIsSelf,
    }
}

pub(super) fn install(m: &mut Mechanics, b: &CharacterBuild) -> Result<(), String> {
    use BattleEvent::*;
    modifiers(m, b)?;
    let me = Some(b.owner.clone());
    let mut listen = |event, subject, action: Option<&str>, effects| {
        m.triggers.push(Trigger {
            owner: b.owner.clone(),
            event,
            subject,
            action: action.map(str::to_owned),
            uses: 0,
            effects,
            expires_on: None,
            duration: 0,
        })
    };
    let mut opening = vec![];
    if b.traces.b1 {
        opening.push(flame(1.));
    }
    if b.traces.b3 {
        opening.push(apply(B3));
    }
    if b.eidolons >= 6 {
        opening.push(flame(6.));
    }
    if b.technique {
        opening.extend([
            gain(n(2.)),
            Effect::SkillPoints { amount: n(1.) },
            Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    amount: 25.,
                    target: ContextTarget,
                }],
            },
        ]);
        listen(WaveStart, None, None, vec![request(TECHNIQUE)]);
    }
    if !opening.is_empty() {
        listen(BattleStart, None, None, opening);
    }
    let enemy = || not(Condition::EventSourceInTeam);
    listen(
        BeforeSkillUse,
        None,
        None,
        vec![when(enemy(), vec![set(ATTACKED, n(0.))])],
    );
    listen(
        BeforeBeingAttacked,
        me.clone(),
        None,
        vec![when(
            all(vec![not(has(FORM)), not(at_least(ATTACKED, 1.))]),
            vec![flame(1.), set(ATTACKED, n(1.))],
        )],
    );
    listen(
        BeforeSkillUse,
        None,
        None,
        vec![when(
            all(vec![
                Condition::EventSourceIsTeammate,
                Condition::SkillTargetsSelf,
                not(has(FORM)),
            ]),
            vec![flame(1.), apply(CRIT)],
        )],
    );
    if b.traces.b2 {
        // 战斗开始提供的护盾也能触发；每个自然回合重新开放一次。
        listen(TurnStart, None, None, vec![set(B2_USED, n(0.))]);
        for event in [Heal, ShieldGained] {
            listen(
                event,
                None,
                None,
                vec![when(
                    all(vec![
                        Condition::EventSourceIsTeammate,
                        recipient(),
                        not(at_least(B2_USED, 1.)),
                    ]),
                    vec![set(B2_USED, n(1.)), apply(B2)],
                )],
            );
        }
        listen(
            EnergyGained,
            me.clone(),
            None,
            vec![when(
                all(vec![Condition::EventSourceIsTeammate, not(has(FORM))]),
                vec![flame(1.)],
            )],
        );
    }
    // 退回本次实际到账的普通能量，保留独立结算的火种。
    listen(
        EnergyGained,
        me.clone(),
        None,
        vec![Effect::DynamicEnergy {
            amount: Expr::Negate {
                value: Expr::Event {
                    field: EventValue::ResourceAmount,
                }
                .into(),
            },
            target: SelfUnit,
        }],
    );
    listen(
        AfterAttack,
        me.clone(),
        None,
        vec![when(
            has(FORM),
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.2,
                flat: 0.,
                target: SelfUnit,
            }],
        )],
    );
    if b.eidolons >= 6 {
        listen(
            DamageResolved,
            me.clone(),
            Some(RAIN),
            vec![when(
                not(Condition::HitAttackType {
                    attack_type: AttackType::TrueDamage,
                }),
                vec![set(
                    TOTAL,
                    add(
                        var(TOTAL),
                        Expr::Event {
                            field: EventValue::Damage,
                        },
                    ),
                )],
            )],
        );
    }
    // 每次受击后的攻击收尾各加一层。未命中的敌方行动在动作结束时补一层。
    let fury = || set(STACKS, add(var(STACKS), n(1.)));
    listen(
        AfterBeingAttacked,
        me.clone(),
        None,
        vec![when(has(GUARD), vec![fury(), set(ATTACKED, n(1.))])],
    );
    listen(
        ActionEnd,
        None,
        None,
        vec![when(
            all(vec![has(GUARD), enemy()]),
            vec![
                when(not(at_least(ATTACKED, 1.)), vec![fury()]),
                when(Condition::NoReadyEnemy, vec![request(COUNTER)]),
            ],
        )],
    );
    let mut start = vec![when(has(GUARD), vec![request(COUNTER)])];
    start.extend(count_enemies());
    listen(ExtraTurnStart, me, None, vec![when(has(FORM), start)]);
    Ok(())
}
