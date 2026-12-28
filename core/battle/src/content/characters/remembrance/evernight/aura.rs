//! 维护长夜在场、至暗之谜和队友忆灵的增益，按入场、离场与转波事件更新目标。

use super::*;

pub(super) const SUMMON_HP: ModifierKey = ModifierKey::new("evernight.summon_hp");

const E1_STEP: f64 = 0.05;
const E4_EVEY_STACKS: f64 = 1. + bonus::E4_EVEY_EFFICIENCY / bonus::E4_SPRITE_EFFICIENCY;

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    turns: Option<(BattleEvent, u32)>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                max_stacks,
                stack_mode: StackMode::ReplaceBySource,
                lifetime: turns.map(|(event, ticks)| Lifetime {
                    event,
                    ticks,
                    unit: TickUnit::Owner,
                }),
            },
            None,
        )
        .map_err(|id| format!("duplicate Evernight modifier {id}"))
}

fn properties(scene: &mut CharacterSetup<'_>, t: &Tuning) -> Result<(), String> {
    let p = t.p;
    let immunity = || change(Property::Immunity(StatusKind::Control), 1.);
    let separate = || change(Property::ExcludeFromInheritance, 1.);
    let crit = |v| change(Property::Bonus(Attribute::CritDamage), v);
    let mut evey = vec![immunity()];
    if t.back.is_some() {
        evey.push(change(Property::Restrict(Permission::Target), 1.));
    } else {
        evey.push(change(Property::TauntRatio, p.aggro));
    }
    let sprite_crit = if t.back.is_some() {
        crit(0.5)
    } else {
        PropertyChange {
            property: Property::conversion(Attribute::CritDamage),
            value: mul(
                Expr::Attribute {
                    stat: Attribute::CritDamage,
                    read: Read::Basic,
                },
                add(n(p.skill), EXTRA_CRIT.read()),
            ),
        }
    };
    let (e6, penetration) = generated_properties::e6();
    for (key, properties) in [
        (EVEY, evey),
        (PRESENT, vec![]),
        (LAST_TARGET, vec![]),
        (READY, vec![]),
        (SPRITE, vec![]),
        (AUTO, vec![change(Property::AutomaticTurn, 1.)]),
        (ENDURANCE, vec![immunity()]),
        (DARKEST, vec![immunity()]),
        (
            DARK_POWER,
            vec![change(Property::DamageBonus, p.damage_bonus)],
        ),
        (
            VULNERABILITY,
            vec![change(Property::Vulnerability, p.vulnerability)],
        ),
        (AURA, vec![change(Property::DamageBonus, p.aura)]),
        (
            TRACES,
            vec![change(
                Property::Bonus(Attribute::CritRate),
                bonus::TRACE_CRIT_RATE,
            )],
        ),
        (
            E2_CRIT,
            vec![crit(if t.back.is_some() {
                2.
            } else {
                bonus::E2_CRIT_DAMAGE
            })],
        ),
        (e6, vec![separate(), penetration]),
        (SUMMON_HP, vec![change(Property::MaxHpRatio, 0.2)]),
        (SPRITE_CRIT, vec![sprite_crit]),
        (
            DAWN,
            vec![PropertyChange {
                property: Property::Bonus(Attribute::CritDamage),
                value: DAWN_BONUS.read(),
            }],
        ),
        (
            POEM,
            vec![PropertyChange {
                property: Property::DamageBonus,
                value: BLESSING.read(),
            }],
        ),
    ] {
        define(scene, key, properties, 1, None)?;
    }
    define(
        scene,
        MOONLIGHT,
        vec![],
        1,
        Some((BattleEvent::TurnStart, p.skill_turns as u32)),
    )?;
    define(
        scene,
        TRACE_CRIT,
        vec![separate(), crit(bonus::TRACE_CRIT_DAMAGE)],
        1,
        Some((BattleEvent::TurnEnd, bonus::TRACE_CRIT_TURNS as u32)),
    )?;
    define(
        scene,
        TALENT,
        vec![separate(), crit(p.talent)],
        1,
        Some((BattleEvent::TurnEnd, p.talent_turns as u32)),
    )?;
    define(scene, CHARGE, vec![], u32::MAX, None)?;
    define(
        scene,
        E4,
        vec![change(
            Property::BreakEfficiency,
            bonus::E4_SPRITE_EFFICIENCY,
        )],
        E4_EVEY_STACKS as u32,
        None,
    )?;
    define(
        scene,
        E1,
        vec![PropertyChange {
            property: Property::Bonus(Attribute::IndependentMultiplier),
            value: mul(
                Expr::TargetAttribute {
                    stat: Attribute::IndependentMultiplier,
                    read: Read::Total,
                    target: EventSource,
                },
                n(E1_STEP),
            ),
        }],
        ((bonus::E1_ONE_ENEMY - 1.) / E1_STEP).round() as u32,
        None,
    )?;
    let points = Expr::Minimum {
        left: SPENT.read().into(),
        right: n(p.haste_cap).into(),
    };
    define(
        scene,
        HASTE,
        vec![PropertyChange {
            property: Property::SpeedAddedRatio,
            value: add(n(p.haste), mul(points, n(p.haste_per_point))),
        }],
        1,
        Some((BattleEvent::TurnStart, 1)),
    )
}

/// 开启至暗之谜并将对应增益和易伤施加到当前在场单位。
pub(super) fn darkest() -> Vec<Effect> {
    vec![
        Effect::Dispel {
            target: SelfUnit,
            kind: StatusKind::Control,
            count: None,
        },
        grant(DARKEST, SelfUnit),
        grant(DARK_POWER, SelfUnit),
        grant(VULNERABILITY, Target::EnemyAuraRecipients),
    ]
}

fn sprite_buffs(target: Target, b: &CharacterBuild) -> Vec<Effect> {
    let mut effects = vec![grant(SPRITE_CRIT, target)];
    if b.traces.b3 {
        effects.push(grant(DAWN, target));
    }
    effects
}

fn apply_to_sprites(effects: &mut Vec<Effect>, buffs: Vec<Effect>) {
    if buffs.is_empty() {
        return;
    }
    for area in [TargetArea::AllIncludingUnselectable, TargetArea::Beyond] {
        effects.push(each(
            TargetSide::Friendly,
            area,
            vec![when(has(SPRITE, ContextTarget), buffs.clone())],
        ));
    }
}

/// 组装战技的忆灵暴击伤害增益。使用战技时按当前属性计算增益。
pub(super) fn moonlight(
    scene: &CharacterSetup<'_>,
    team: &Team,
    b: &CharacterBuild,
) -> Vec<Effect> {
    let mut effects = vec![grant(MOONLIGHT, SelfUnit)];
    if b.traces.b3 {
        effects.push(COUNT.set(n(0.)));
        for (index, unit) in scene.participants() {
            if scene.line_row(index) == Some(BattleRow::Front)
                && team.paths.get(&unit.id) == Some(&CharacterPath::Remembrance)
            {
                effects.push(each(
                    TargetSide::Friendly,
                    TargetArea::AllyIncludingUnselectable(unit.id),
                    vec![COUNT.set(add(COUNT.read(), n(1.)))],
                ));
            }
        }
        for (threshold, value) in [
            (1., bonus::DAWN_ONE),
            (2., bonus::DAWN_TWO),
            (3., bonus::DAWN_THREE),
            (4., bonus::DAWN_FOUR_PLUS),
        ] {
            effects.push(when(
                at_least(COUNT.read(), threshold),
                vec![DAWN_BONUS.set(n(value))],
            ));
        }
    }
    apply_to_sprites(&mut effects, sprite_buffs(ContextTarget, b));
    effects
}

/// 在一组攻击中记录命中情况，在攻击结束时清理计数。
fn first_eidolon(scene: &mut CharacterSetup<'_>) {
    let mut apply = vec![
        revoke(E1),
        COUNT.set(n(0.)),
        Effect::WithTargets {
            selection: TargetSelection {
                count: Some(4),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![COUNT.set(add(COUNT.read(), n(1.)))],
        },
    ];
    for (enemies, multiplier) in [
        (1., bonus::E1_ONE_ENEMY),
        (2., bonus::E1_TWO_ENEMIES),
        (3., bonus::E1_THREE_ENEMIES),
        (4., bonus::E1_FOUR_PLUS_ENEMIES),
    ] {
        let stacks = ((multiplier - 1.) / E1_STEP).round();
        apply.push(when(
            Condition::Compare {
                left: COUNT.read(),
                comparison: Comparison::Equal,
                right: n(enemies),
            },
            vec![Effect::AddModifier {
                id: E1.into(),
                target: EventSource,
                stacks: n(stacks),
            }],
        ));
    }
    listen(
        scene,
        BattleEvent::BeforeGroupHit,
        None,
        None,
        vec![when(has(SPRITE, EventSource), apply)],
    );
    listen(
        scene,
        BattleEvent::AfterAttack,
        None,
        None,
        vec![when(has(SPRITE, EventSource), vec![revoke(E1)])],
    );
}

/// 登记光环与生效时机。忆灵重召、敌人换波和原地转阶段分别刷新对应状态。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    t: &Tuning,
    sprite: UnitId,
) -> Result<(), String> {
    properties(scene, t)?;
    let owner = scene.owner();
    let mut opening = Vec::new();
    if t.summon_gain > 0. {
        opening.push(grant(SUMMON_HP, SelfUnit));
    }
    if b.traces.b1 || t.back.is_some() {
        opening.push(grant(TRACES, SelfUnit));
    }
    if b.eidolons >= 2 {
        opening.push(grant(E2_CRIT, SelfUnit));
    }
    let mut revival = opening.clone();
    if b.eidolons >= 6 {
        opening.push(grant(E6, Target::TeamAuraRecipients));
        listen(
            scene,
            BattleEvent::Revive,
            None,
            None,
            vec![grant(E6, Target::TeamAuraRecipients)],
        );
    }
    scene.add_opening(priority::EnterBattle::GlobalBuff, opening);

    let mut ally = vec![grant(SPRITE, EventTarget)];
    let mut restore = Vec::new();
    if t.back.is_some() {
        ally.push(grant(SPRITE_CRIT, EventTarget));
        restore.push(grant(SPRITE_CRIT, ContextTarget));
    } else {
        ally.push(when(has(MOONLIGHT, SelfUnit), sprite_buffs(EventTarget, b)));
    }
    if b.eidolons >= 4 {
        ally.push(grant(E4, EventTarget));
        restore.push(grant(E4, ContextTarget));
    }
    if t.back.is_none() {
        ally = vec![when(
            not(Condition::EventSourceOnRow {
                row: BattleRow::Back,
                roster_only: true,
            }),
            ally,
        )];
    }
    if b.eidolons >= 6 {
        ally.push(grant(E6, EventTarget));
    }
    listen(scene, BattleEvent::MemospriteEnter, None, None, ally);
    let mut present = vec![grant(PRESENT, SelfUnit)];
    if t.back.is_none() {
        present.push(grant(AURA, SelfUnit));
    }
    if b.eidolons >= 4 {
        present.push(Effect::AddModifier {
            id: E4.into(),
            stacks: n(E4_EVEY_STACKS),
            target: OwnedMemosprite,
        });
    }
    apply_to_sprites(&mut revival, restore);
    revival.push(when(has(EVEY, OwnedMemosprite), present.clone()));
    listen(scene, BattleEvent::Revive, Some(owner), None, revival);

    let mut entrance = vec![grant(EVEY, EventTarget)];
    entrance.extend(present);
    if t.summon_heal > 0. {
        entrance.push(SPRITE_HP.set(hp(EventTarget)));
    }
    if t.back.is_none() {
        entrance.extend([
            grant(AUTO, EventTarget),
            Effect::MakeTargetReady {
                target: EventTarget,
            },
        ]);
    }
    entrance.push(memoria::ready(t));
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        Some(sprite),
        None,
        entrance,
    );
    let mut exit = vec![revoke(PRESENT), revoke(AURA)];
    if t.back.is_none() {
        exit.push(grant(HASTE, SelfUnit));
    }
    exit.push(SPENT.set(n(0.)));
    listen(scene, BattleEvent::MemospriteExit, Some(sprite), None, exit);
    if b.eidolons >= 1 {
        first_eidolon(scene);
    }
    if t.back.is_none() {
        listen(
            scene,
            BattleEvent::TurnStart,
            Some(owner),
            None,
            vec![
                when(
                    not(has(MOONLIGHT, SelfUnit)),
                    vec![revoke(SPRITE_CRIT), revoke(DAWN)],
                ),
                when(
                    all(vec![has(DARKEST, SelfUnit), not(has(CHARGE, SelfUnit))]),
                    vec![revoke(DARKEST), revoke(DARK_POWER), revoke(VULNERABILITY)],
                ),
            ],
        );
    }
    for event in [
        BattleEvent::EnemyEntered,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::WaveStart,
        BattleEvent::Revive,
    ] {
        listen(
            scene,
            event,
            None,
            None,
            vec![
                when(
                    has(DARKEST, SelfUnit),
                    vec![grant(VULNERABILITY, Target::EnemyAuraRecipients)],
                ),
                memoria::ready(t),
            ],
        );
    }
    listen(
        scene,
        BattleEvent::Death,
        Some(owner),
        None,
        vec![
            revoke(SPRITE_CRIT),
            revoke(DAWN),
            revoke(TALENT),
            revoke(TRACE_CRIT),
            revoke(LAST_TARGET),
            revoke(VULNERABILITY),
            revoke(E6),
            revoke(E4),
            revoke(E1),
            revoke(PRESENT),
            revoke(AURA),
            revoke(DARK_POWER),
            revoke(DARKEST),
            revoke(CHARGE),
            revoke(MOONLIGHT),
            revoke(ENDURANCE),
        ],
    );
    Ok(())
}
