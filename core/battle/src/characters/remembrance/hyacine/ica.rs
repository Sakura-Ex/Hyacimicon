use super::*;

const DAMAGE: &str = "hyacine.damage";
const LOST: &str = "hyacine.lost";

pub(crate) struct Back {
    pub heal_ratio: f64,
    pub heal_flat: f64,
    pub cost: f64,
    pub damage_bonus: f64,
    pub stacks: u32,
    pub ticks: u32,
}

fn recorded() -> Expr {
    Expr::VariableOrDefault {
        key: HEALING.into(),
        default: 0.,
    }
}

fn record(target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: HEALING.into(),
        value,
    }
}

pub(crate) fn ica_skill(input: &CharacterBuild, ratio: f64, clear: f64) -> Action {
    let total = Expr::TargetVariable {
        target: MemospriteOwner,
        key: HEALING.into(),
        default: 0.,
    };

    let mut effects = hit(input, AllEnemies, 0., mul(total, ratio));

    // SetDynamicValue 在接收者上求值，累计治疗始终保存在主人实例。
    effects.push(record(MemospriteOwner, mul(recorded(), 1. - clear)));

    effects.push(Effect::RegenerateEnergy {
        amount: n(5.),
        target: MemospriteOwner,
    });

    Action {
        id: ICA_SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

pub(crate) fn install_ica(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    action: Action,
    hp_ratio: f64,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let owner = &input.owner;
    let id = format!("{owner}/ica");

    if m.memosprites
        .iter()
        .any(|s| s.owner == *owner || s.unit.id == id)
        || m.memosprite_inheritance.contains_key(&id)
        || m.element_profiles.contains_key(&id)
    {
        return Err(format!("conflicting Ica configuration for {owner}"));
    }

    let profile = m
        .element_profiles
        .get(owner)
        .ok_or("missing Hyacine element")?
        .clone();

    let mut stats = scene.allies[index].stats.clone();

    stats.speed = 0.;
    stats.max_hp = 0.;
    stats.taunt = 125.;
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
            hp_ratio
        } else {
            1.
        },
    })
    .collect();

    let slot = m
        .ally_positions
        .iter()
        .chain(m.memosprites.iter().map(|s| &s.position))
        .filter_map(|p| match p {
            BattlePosition::Line { slot, .. } => Some(*slot),
            _ => None,
        })
        .max()
        .map_or(scene.allies.len().max(8), |n| {
            scene.allies.len().max(n.saturating_add(1))
        });

    m.element_profiles.insert(id.clone(), profile);
    m.memosprite_inheritance.insert(id.clone(), rules);
    m.automatic_allies.insert(id.clone());
    m.inactive_turns.insert(id.clone());
    m.uninterruptible_extra_turns.insert(id.clone());
    m.turn_ticks_on_action.insert(ICA_SKILL.to_owned());

    m.memosprites.push(Memosprite {
        owner: owner.clone(),
        unit: Unit {
            id,
            stats,
            initial_hp: 0.,
            initial_energy: 0.,
            max_energy: 0.,
            revival: None,
            actions: vec![action],
        },
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        },
        dismiss_on_owner_death: true,
        currency_wars: m.currency_wars.get(index).cloned(),
    });

    Ok(())
}

fn talent(input: &CharacterBuild) -> Back {
    let e5 = u8::from(input.eidolons >= 5);
    let level = f64::from(4 + input.levels.memosprite_talent + e5);
    let index = usize::from(input.levels.talent + 2 * e5 - 1);

    Back {
        heal_ratio: 0.002 * level,
        heal_flat: 2. * level,
        cost: 0.04,
        damage_bonus: [
            0.4, 0.44, 0.48, 0.52, 0.56, 0.6, 0.65, 0.7, 0.75, 0.8, 0.84, 0.88,
        ][index],
        ticks: 2,
        stacks: 3,
    }
}

fn recovery(rule: &Back, back: bool) -> Effect {
    let heal = |target| Effect::DynamicHeal {
        target,
        amount: add(
            mul(
                Expr::TargetHealth {
                    target: MemospriteOwner,
                    field: TargetHealthField::MaxHp,
                },
                rule.heal_ratio,
            ),
            n(rule.heal_flat),
        ),
    };

    // 4.7 后台配置 6021、6072、6164 均选择 AllLightTeam。
    // 标记写入时已限定阵位，后台失血不会触发本次耗血。
    let marked = vec![when(
        has(LOST, ContextTarget),
        vec![remove(LOST, ContextTarget), heal(ContextTarget)],
    )];
    let (targeted, extra) = if back {
        (front(marked), front(vec![heal(ContextTarget)]))
    } else {
        (
            each(marked),
            when(has(SUNNY, MemospriteOwner), vec![heal(AllAllies)]),
        )
    };

    // 一次检查只消耗一次生命，随后依次结算失血目标和额外群疗。
    when(
        has(LOST, AllAllies),
        vec![
            Effect::ConsumeHp {
                cost: HpCost::Max { ratio: rule.cost },
                minimum_hp: 1.,
                target: SelfUnit,
            },
            targeted,
            extra,
        ],
    )
}

pub(crate) fn common(
    m: &mut Mechanics,
    input: &CharacterBuild,
    back: Option<Back>,
) -> Result<(), String> {
    let owner = &input.owner;
    let id = format!("{owner}/ica");
    let permanent = back.is_some();
    let rule = back.unwrap_or_else(|| talent(input));

    let mut properties = vec![change(Property::Immunity(StatusKind::Debuff), 1.)];

    if !permanent && input.traces.b1 {
        properties.push(change(Property::HealingBonusBelowHalf, 0.25));
    }

    status(m, ICA, properties, 1, None)?;
    // 失血标记属于施加它的小伊卡实例，累计治疗另存于主人。
    // 群攻可能先使队友失血、再击杀小伊卡，此时尚未进入行动后补疗。
    // 在原实例退场时清除未消费的标记，避免重召后重复补疗。
    // TickUnit::Source 按实例索引匹配，覆盖死亡退场和主动收回。
    status(
        m,
        LOST,
        vec![],
        1,
        Some(Lifetime {
            event: BattleEvent::MemospriteExit,
            unit: TickUnit::Source,
            ticks: 1,
        }),
    )?;

    status(
        m,
        DAMAGE,
        vec![change(Property::DamageBonus, rule.damage_bonus)],
        rule.stacks,
        Some(Lifetime {
            event: BattleEvent::ActionEnd,
            unit: TickUnit::Owner,
            ticks: rule.ticks,
        }),
    )?;

    listen(
        m,
        &id,
        BattleEvent::MemospriteEnter,
        Some(&id),
        vec![apply(ICA, SelfUnit)],
    );

    // 两个治疗来源共用主人记录，治疗量包含溢出。秘技可在首次召唤前写入。
    let sky = |key: &str| Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    };
    let has_sky = || Condition::Compare {
        left: sky("cyrene.sky"),
        comparison: Comparison::Greater,
        right: n(0.),
    };
    listen(
        m,
        owner,
        BattleEvent::ActionEnd,
        Some(owner),
        vec![when(
            Condition::All {
                conditions: vec![
                    has_sky(),
                    Condition::Any {
                        conditions: vec![
                            Condition::ActionKind {
                                kind: ActionKind::Skill,
                            },
                            Condition::ActionKind {
                                kind: ActionKind::Ultimate,
                            },
                        ],
                    },
                ],
            },
            vec![Effect::SetDynamicValue {
                key: "cyrene.sky".into(),
                target: SelfUnit,
                value: add(sky("cyrene.sky"), n(-1.)),
            }],
        )],
    );
    for source in [owner, &id] {
        let mut effects = vec![];
        if source == owner {
            effects.push(when(
                has_sky(),
                vec![record(
                    SelfUnit,
                    add(
                        recorded(),
                        Expr::Multiply {
                            left: Expr::Event {
                                field: EventValue::Healing,
                            }
                            .into(),
                            right: sky("cyrene.sky_ratio").into(),
                        },
                    ),
                )],
            ));
        }
        effects.extend([
            record(
                SelfUnit,
                add(
                    recorded(),
                    Expr::Event {
                        field: EventValue::Healing,
                    },
                ),
            ),
            apply(DAMAGE, OwnedMemosprite),
        ]);
        listen(m, owner, BattleEvent::Heal, Some(source), effects);
    }

    // 后台配置 5894 排除战斗事件。小伊卡自身耗血也不产生补疗标记。
    listen(
        m,
        &id,
        BattleEvent::AllyHpLost,
        None,
        vec![when(
            Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                }
                .into(),
            },
            vec![on_ally_loss(permanent, apply(LOST, EventTarget))],
        )],
    );

    for event in [BattleEvent::TurnStart, BattleEvent::ActionEnd] {
        listen(m, &id, event, None, vec![recovery(&rule, permanent)]);
    }

    let request = Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: Some(ICA_SKILL.into()),
        target: SelfUnit,
    };

    listen(
        m,
        &id,
        BattleEvent::ActionEnd,
        Some(owner),
        vec![if permanent {
            request
        } else {
            when(has(SUNNY, MemospriteOwner), vec![request])
        }],
    );

    Ok(())
}
