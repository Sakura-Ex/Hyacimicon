//! 共舞者、败谢和六魂的选人。选人时先遍历候选，再向胜出者施加状态。
use super::*;

const CHOSEN: VariableKey = VariableKey::new(3, "dahlia/chosen");
const ELEMENT: VariableKey = VariableKey::new(4, "dahlia/element");
const TOTAL: VariableKey = VariableKey::new(5, "dahlia/damage");
const SHARE: ModifierKey = ModifierKey::new("dahlia/share");
const TYPES: [(Element, ModifierKey, ModifierKey); 7] = [
    (Element::Fire, WILT, ENTRY),
    (
        Element::Physical,
        ModifierKey::new("dahlia/wilt/physical"),
        ModifierKey::new("dahlia/entry/physical"),
    ),
    (
        Element::Ice,
        ModifierKey::new("dahlia/wilt/ice"),
        ModifierKey::new("dahlia/entry/ice"),
    ),
    (
        Element::Thunder,
        ModifierKey::new("dahlia/wilt/thunder"),
        ModifierKey::new("dahlia/entry/thunder"),
    ),
    (
        Element::Wind,
        ModifierKey::new("dahlia/wilt/wind"),
        ModifierKey::new("dahlia/entry/wind"),
    ),
    (
        Element::Quantum,
        ModifierKey::new("dahlia/wilt/quantum"),
        ModifierKey::new("dahlia/entry/quantum"),
    ),
    (
        Element::Imaginary,
        ModifierKey::new("dahlia/wilt/imaginary"),
        ModifierKey::new("dahlia/entry/imaginary"),
    ),
];

fn candidates(scene: &CharacterSetup<'_>, team: &Team, opening: bool, share: bool) -> Vec<Effect> {
    let mut select = vec![
        remove(PARTNER, ParticipantRoster),
        apply(PARTNER, SelfUnit),
        set(BEST, n(-1.)),
        set(CHOSEN, n(-1.)),
        set(ELEMENT, n(Element::Fire as u8 as f64)),
    ];
    let mut grant = vec![];
    for (i, unit) in scene.participants().filter(|(i, _)| *i != scene.index()) {
        let base = team
            .break_profiles
            .get(&unit.id)
            .map_or(0., |p| p.break_effect);
        let score = if opening && team.input.initiator.as_ref() == Some(&unit.id) {
            n(f64::MAX)
        } else {
            add(
                n(base),
                Expr::TargetAttribute {
                    target: ContextTarget,
                    stat: Attribute::BreakEffect,
                    read: Read::Total,
                },
            )
        };
        let element = team
            .elements
            .get(&unit.id)
            .copied()
            .unwrap_or(Element::Fire);
        select.push(allies(
            TargetArea::Ally(i),
            vec![when(
                compare(score.clone(), Comparison::Greater, read(BEST, SelfUnit)),
                vec![
                    set(BEST, score),
                    set(CHOSEN, n(i as f64)),
                    set(ELEMENT, n(element as u8 as f64)),
                ],
            )],
        ));
        grant.push(when(
            compare(read(CHOSEN, SelfUnit), Comparison::Equal, n(i as f64)),
            vec![allies(
                TargetArea::Ally(i),
                vec![apply(PARTNER, ContextTarget)],
            )],
        ));
    }
    select.extend(grant);
    if share {
        select.extend(share_others());
    }
    select
}

/// 一魂按当前共舞关系互斥分配倍率。旧共舞者复活时也要补回基础倍率。
fn share_others() -> Vec<Effect> {
    vec![
        remove(SHARE, ParticipantRoster),
        allies(
            TargetArea::AllIncludingUnselectable,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::ContextTargetIsCharacter,
                        not(has(PARTNER, ContextTarget)),
                    ],
                },
                vec![apply(SHARE, ContextTarget)],
            )],
        ),
    ]
}

/// 死亡事件中的目标已经不能通过存活状态查询。按原阵位复核，
/// 临时离场、复活与开战者无效时均从剩余候选重选。
fn recheck(scene: &CharacterSetup<'_>, team: &Team, share: bool) -> Vec<Effect> {
    let mut effects = vec![set(BEST, n(0.))];
    for (i, _) in scene.participants().filter(|(i, _)| *i != scene.index()) {
        effects.push(when(
            compare(read(CHOSEN, SelfUnit), Comparison::Equal, n(i as f64)),
            vec![allies(
                TargetArea::Ally(i),
                vec![when(has(PARTNER, ContextTarget), vec![set(BEST, n(1.))])],
            )],
        ));
    }
    effects.push(when(
        Condition::Any {
            conditions: vec![
                not(has(PARTNER, SelfUnit)),
                compare(read(BEST, SelfUnit), Comparison::Equal, n(0.)),
            ],
        },
        candidates(scene, team, false, share),
    ));
    effects
}

/// 每种共舞组合只登记一个负面状态，刷新时同步更新弱点并替换入场版败谢。
pub(super) fn wilt(kit: &Kit, target: Target, entry: bool, e2: bool) -> Vec<Effect> {
    if kit.per_star.is_some() {
        let mut effects = vec![];
        if !entry && e2 {
            effects.push(remove(ENTRY, target));
        }
        effects.push(apply(if entry { ENTRY } else { WILT }, target));
        return effects;
    }
    let mut effects = vec![];
    for (element, normal, short) in TYPES {
        if !entry {
            if e2 {
                effects.push(remove(short, target));
            }
            effects.push(when(
                compare(
                    read(ELEMENT, SelfUnit),
                    Comparison::NotEqual,
                    n(element as u8 as f64),
                ),
                vec![remove(normal, target)],
            ));
        }
        effects.push(when(
            compare(
                read(ELEMENT, SelfUnit),
                Comparison::Equal,
                n(element as u8 as f64),
            ),
            vec![apply(if entry { short } else { normal }, target)],
        ));
    }
    effects
}

/// 二魂的常驻减抗随大丽花在场而生效。切换阶段可能清空首领状态，
/// 此时只补回减抗，角色创建时触发的短期败谢仍由入场事件施加。
fn register_wilt(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    let e2 = b.eidolons >= 2;
    for (element, normal, short) in TYPES {
        let mut elements = vec![Element::Fire];
        if kit.per_star.is_some() {
            for &e in team.elements.values() {
                if !elements.contains(&e) {
                    elements.push(e);
                }
            }
        } else if element != Element::Fire {
            elements.push(element);
        }
        for (id, duration) in [(normal, 4), (short, 3)] {
            if id == short && !e2 {
                continue;
            }
            register(
                scene,
                id,
                vec![prop(Property::DefenseReductionTaken, kit.defense)],
                turns(duration),
                true,
            )?;
            scene.register_weaknesses(id, elements.clone());
        }
        if kit.per_star.is_some() {
            break;
        }
    }
    if e2 {
        register(
            scene,
            RES,
            vec![prop(Property::Bonus(Attribute::Resistance), -0.2)],
            None,
            false,
        )?;
        let mut entry = vec![apply(RES, EventTarget)];
        entry.extend(wilt(kit, EventTarget, true, true));
        listen(scene, BattleEvent::EnemyEntered, false, entry);
        listen(
            scene,
            BattleEvent::EnemyPhaseChanged,
            false,
            vec![when(
                not(has(RES, EventTarget)),
                vec![apply(RES, EventTarget)],
            )],
        );
        listen(
            scene,
            BattleEvent::Death,
            true,
            vec![remove(RES, Target::EnemyAuraRecipients)],
        );
        listen(
            scene,
            BattleEvent::Revive,
            true,
            vec![apply(RES, Target::EnemyAuraRecipients)],
        );
    }
    Ok(())
}

/// 后台六魂按本场累计有效伤害选前台角色。同值时取阵位靠前者。
pub(super) fn advance(back: bool) -> Vec<Effect> {
    let advance = Effect::AdvanceNext {
        fraction: 0.2,
        target: ContextTarget,
    };
    if !back {
        return vec![allies(
            TargetArea::All,
            vec![when(has(PARTNER, ContextTarget), vec![advance])],
        )];
    }
    let area = TargetArea::RosterRow(BattleRow::Front);
    vec![
        set(BEST, n(-1.)),
        allies(
            area,
            vec![when(
                has(PARTNER, ContextTarget),
                vec![set(
                    BEST,
                    Expr::Maximum {
                        left: read(BEST, SelfUnit).into(),
                        right: read(TOTAL, ContextTarget).into(),
                    },
                )],
            )],
        ),
        allies(
            area,
            vec![when(
                Condition::All {
                    conditions: vec![
                        has(PARTNER, ContextTarget),
                        compare(
                            read(TOTAL, ContextTarget),
                            Comparison::Equal,
                            read(BEST, SelfUnit),
                        ),
                    ],
                },
                vec![set(BEST, n(-1.)), advance],
            )],
        ),
    ]
}

/// 本体一魂把基础倍率分享给全队，共舞者在此基础上再加四成。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    scene.set_variable(CHOSEN, -1.)?;
    scene.set_variable(ELEMENT, Element::Fire as u8 as f64)?;
    let mut opening = vec![];
    let mut cleanup = vec![remove(PARTNER, ParticipantRoster)];
    let mut props = vec![];
    let share = b.eidolons >= 1 && kit.per_star.is_none();
    if share {
        register(
            scene,
            SHARE,
            vec![prop(Property::SuperBreak, kit.partner_break)],
            None,
            false,
        )?;
        cleanup.push(remove(SHARE, ParticipantRoster));
    }
    let ratio = kit.partner_break + if b.eidolons >= 1 { 0.4 } else { 0. };
    props.push(prop(Property::SuperBreak, ratio));
    if b.eidolons >= 6 {
        props.push(prop(Property::Bonus(Attribute::BreakEffect), 1.5));
    }
    if kit.back {
        props.push(prop(Property::Bonus(Attribute::BreakEffect), 0.8));
    }
    if let Some(rate) = kit.per_star {
        let stars: f64 = scene
            .participants()
            .map(|(_, u)| f64::from(team.stars.get(&u.id).copied().unwrap_or(1)))
            .sum();
        props.push(prop(
            Property::Bonus(Attribute::ResistancePenetration),
            rate * stars,
        ));
        opening.push(apply(PARTNER, ParticipantRoster));
        listen(
            scene,
            BattleEvent::Revive,
            false,
            vec![when(
                Condition::EventTargetInTeam,
                vec![apply(PARTNER, ParticipantRoster)],
            )],
        );
    } else {
        opening.extend(candidates(scene, team, true, share));
        let check = recheck(scene, team, share);
        listen(
            scene,
            BattleEvent::Death,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventTargetInTeam,
                        not(Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        }),
                    ],
                },
                check.clone(),
            )],
        );
        listen(
            scene,
            BattleEvent::BeforeSkillUse,
            false,
            vec![when(Condition::EventSourceInTeam, check.clone())],
        );
        let mut revive = check;
        if share {
            revive.extend(share_others());
        }
        listen(
            scene,
            BattleEvent::Revive,
            false,
            vec![when(Condition::EventTargetInTeam, revive)],
        );
    }
    if kit.back && b.eidolons >= 6 {
        scene.set_variable(TOTAL, 0.)?;
        listen(
            scene,
            BattleEvent::DamageResolved,
            false,
            vec![when(
                Condition::TeamDamageToEnemy,
                vec![Effect::SetDynamicValue {
                    target: EventSource,
                    key: TOTAL.into(),
                    value: add(
                        read(TOTAL, EventSource),
                        Expr::Event {
                            field: EventValue::EffectiveDamage,
                        },
                    ),
                }],
            )],
        );
    }
    register(scene, PARTNER, props, None, false)?;
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    listen(scene, BattleEvent::Death, true, cleanup);
    register_wilt(scene, b, team, kit)
}
