use super::*;

fn modifiers(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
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
        scene
            .register_modifier(
                id.name(),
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
                },
                None,
            )
            .map_err(|id| format!("conflicting Phainon modifier {id:?}"))?;
    }
    Ok(())
}

pub(super) fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn recipient() -> Condition {
    Condition::EventFlag {
        flag: EventFlag::TargetIsSelf,
    }
}

pub(super) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    use BattleEvent::*;
    modifiers(scene, b)?;
    let owner = scene.owner().to_owned();
    let me = Some(owner.clone());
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
            SCOURGE.set(scourge_after_gain(SCOURGE.read(), n(2.))),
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
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    let mut listen = |event, subject, action: Option<ActionKey>, effects| {
        scene.add_trigger(Trigger {
            owner: owner.clone(),
            event,
            subject,
            action: action.map(String::from),
            uses: 0,
            effects,
            expires_on: None,
            duration: 0,
        })
    };
    // 一魂在本体发动终结技时生效。实体继承增益，归队后本体继续计算剩余持续时间。
    if b.eidolons >= 1 {
        listen(BeforeSkillUse, me.clone(), Some(ULTIMATE), vec![apply(E1)]);
    }
    if b.technique {
        listen(WaveStart, None, None, vec![request(TECHNIQUE)]);
    }
    let enemy = || not(Condition::EventSourceInTeam);
    listen(
        BeforeSkillUse,
        None,
        None,
        vec![when(enemy(), vec![ATTACKED.set(n(0.))])],
    );
    listen(
        BeforeBeingAttacked,
        me.clone(),
        None,
        vec![when(
            not(at_least(ATTACKED.read(), 1.)),
            vec![flame(1.), ATTACKED.set(n(1.))],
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
            ]),
            vec![flame(1.), apply(CRIT)],
        )],
    );
    if b.traces.b2 {
        // 战斗开始提供的护盾也能触发；每个自然回合重新开放一次。
        listen(TurnEnd, None, None, vec![B2_USED.set(n(0.))]);
        for event in [Heal, ShieldGained] {
            listen(
                event,
                None,
                None,
                vec![when(
                    all(vec![
                        Condition::EventSourceIsTeammate,
                        recipient(),
                        not(at_least(B2_USED.read(), 1.)),
                    ]),
                    vec![B2_USED.set(n(1.)), apply(B2)],
                )],
            );
        }
        // SkillTree02_SubListener 只在队友施技期间开放，首次回能即关闭。
        listen(
            BeforeSkillUse,
            None,
            None,
            vec![when(
                Condition::EventSourceIsTeammate,
                vec![ENERGY_READY.set(n(1.))],
            )],
        );
        listen(ActionEnd, None, None, vec![ENERGY_READY.set(n(0.))]);
        listen(
            EnergyGained,
            me.clone(),
            None,
            vec![when(
                all(vec![
                    Condition::EventSourceIsTeammate,
                    at_least(ENERGY_READY.read(), 1.),
                ]),
                vec![ENERGY_READY.set(n(0.)), flame(1.)],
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
    Ok(())
}
