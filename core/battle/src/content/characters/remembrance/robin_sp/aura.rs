//! 安装乐手易伤、攻击力与暴伤分支、Fever 结界，并按施加来源撤销离场效果。
use super::*;

const TEAM: ModifierKey = ModifierKey::new("robin_sp.team");
const CRIT: ModifierKey = ModifierKey::new("robin_sp.crit");
pub(super) const SONG: ModifierKey = ModifierKey::new("robin_sp.technique");
const SHARED: ModifierKey = ModifierKey::new("robin_sp.shared");
const ATTACK: ModifierKey = ModifierKey::new("robin_sp.attack");
const CHORD: ModifierKey = ModifierKey::new("robin_sp.chord");
const EXPOSE: ModifierKey = ModifierKey::new("robin_sp.expose");
const FIELD: ModifierKey = ModifierKey::new("robin_sp.field");
const SPEED: ModifierKey = ModifierKey::new("robin_sp.speed");

fn fixed(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn dynamic(target: Attribute, value: Expr) -> PropertyChange {
    PropertyChange {
        property: Property::Conversion {
            target,
            layer: Layer::Extra,
        },
        value,
    }
}
fn separate() -> PropertyChange {
    fixed(Property::ExcludeFromInheritance, 1.)
}
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    turns: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks,
                stack_mode: StackMode::ReplaceBySource,
                lifetime: turns.then_some(Lifetime {
                    event: BattleEvent::TurnStart,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
            },
            None,
        )
        .map_err(|name| format!("conflicting Robin SP modifier {name}"))
}
fn amount(id: ModifierKey, target: Target, stacks: Expr) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks,
    }
}
fn each(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AllIncludingUnselectable,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}
fn shared_bonus(id: ModifierKey, target: Target) -> Effect {
    branch(
        Condition::OwnerHasModifier {
            id: SHARED.into(),
            target,
        },
        vec![amount(id, target, n(2.))],
        vec![grant(id, target)],
    )
}

/// 比较基础区攻击力，避免上一次分配的攻击力反过来影响本次选择。相等时分配暴击伤害。
pub(super) fn chord(target: Target, wars: bool) -> Effect {
    let attack = |target| Expr::TargetAttribute {
        target,
        stat: Attribute::Attack,
        read: Read::Basic,
    };
    let set = |id, old: ModifierKey| {
        let changes = vec![
            Effect::RemoveModifier {
                id: old.into(),
                target,
                from_any_source: false,
            },
            if wars {
                shared_bonus(id, target)
            } else {
                grant(id, target)
            },
        ];
        if wars {
            vec![when(not(has(id, target)), changes)]
        } else {
            changes
        }
    };
    branch(
        compare(attack(target), Comparison::Greater, attack(SelfUnit)),
        set(ATTACK, CHORD),
        set(CHORD, ATTACK),
    )
}

pub(super) fn expose() -> Effect {
    amount(
        EXPOSE,
        Target::EnemyAuraRecipients,
        add(n(1.), MEMBERS.read()),
    )
}

pub(super) fn begin(b: &CharacterBuild, t: &Tuning) -> Vec<Effect> {
    let mut effects = vec![revoke(WAIT)];
    if !t.back {
        for target in [SelfUnit, OwnedMemosprite] {
            effects.push(Effect::Dispel {
                kind: StatusKind::Control,
                count: None,
                target,
            });
        }
    }
    effects.extend([grant(FEVER, SelfUnit), grant(PLAY, OwnedMemosprite)]);
    if b.eidolons >= 4 {
        effects.push(grant(SPEED, OwnedMemosprite));
    }
    effects.push(field(t.wars));
    effects
}

fn field(wars: bool) -> Effect {
    if wars {
        each(vec![shared_bonus(FIELD, ContextTarget)])
    } else {
        grant(FIELD, TeamAuraRecipients)
    }
}

pub(super) fn clear() -> Vec<Effect> {
    [PLAY, SPEED, FEVER, FIELD, EXPOSE, WAIT, MUSICIAN]
        .into_iter()
        .map(revoke)
        .collect()
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    t: &Tuning,
) -> Result<(), String> {
    for id in [MUSICIAN, SUPPORT, CHARGED, ENCORE, USING, SHARED] {
        define(scene, id, vec![], 1, false)?;
    }
    if b.eidolons >= 6 {
        scene
            .register_modifier(
                AI_LOCK.name(),
                ModifierDefinition {
                    properties: vec![],
                    max_stacks: 1,
                    stack_mode: StackMode::ReplaceBySource,
                    lifetime: Some(Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks: 1,
                    }),
                },
                None,
            )
            .map_err(|name| format!("conflicting Robin SP modifier {name}"))?;
    }
    define(
        scene,
        GUEST,
        vec![fixed(Property::Restrict(Permission::AdvanceOthers), 1.)],
        1,
        true,
    )?;
    define(
        scene,
        WAIT,
        vec![fixed(Property::Restrict(Permission::Timeline), 1.)],
        1,
        false,
    )?;
    let mut properties = vec![separate(), dynamic(Attribute::DamageBonus, linear(t.bonus))];
    if !t.back {
        properties.push(fixed(Property::Immunity(StatusKind::Control), 1.));
    }
    define(scene, PLAY, properties.clone(), 1, false)?;
    properties.push(fixed(Property::Restrict(Permission::NaturalTurn), 1.));
    define(scene, FEVER, properties, 1, false)?;
    define(
        scene,
        SPEED,
        vec![dynamic(
            Attribute::Speed,
            mul(n(t.sprite_speed), linear([0.2, 0.005])),
        )],
        1,
        false,
    )?;
    define(
        scene,
        FIELD,
        vec![
            separate(),
            dynamic(Attribute::DefenseIgnore, linear(t.ignore)),
        ],
        2,
        false,
    )?;
    define(
        scene,
        EXPOSE,
        vec![fixed(Property::Vulnerability, t.vulnerability / 2.)],
        4,
        false,
    )?;
    define(
        scene,
        CRIT,
        vec![separate(), fixed(Property::Bonus(Attribute::CritRate), 0.5)],
        1,
        false,
    )?;
    define(
        scene,
        SONG,
        vec![separate(), fixed(Property::DamageBonus, 0.3)],
        1,
        true,
    )?;
    let [a, da, c, dc] = t.chord;
    let chord_stat = |stat, value| {
        if t.wars {
            dynamic(stat, value)
        } else {
            PropertyChange {
                property: Property::snapshot(stat),
                value,
            }
        }
    };
    let hp = Expr::TargetHealth {
        target: SelfUnit,
        field: TargetHealthField::MaxHp,
    };
    let hp = if t.wars { min(hp, n(10000.)) } else { hp };
    define(
        scene,
        ATTACK,
        vec![
            separate(),
            chord_stat(Attribute::Attack, mul(hp, linear([a, da]))),
        ],
        2,
        !t.wars,
    )?;
    define(
        scene,
        CHORD,
        vec![
            separate(),
            chord_stat(Attribute::CritDamage, linear([c, dc])),
        ],
        2,
        !t.wars,
    )?;

    let mut team_props = vec![separate()];
    if b.eidolons >= 2 {
        team_props.push(fixed(
            Property::Bonus(Attribute::ResistancePenetration),
            0.18,
        ));
    }
    for (summons_only, rate) in [(true, t.per_summon), (false, t.per_unit)] {
        if rate > 0. {
            team_props.push(dynamic(
                Attribute::CritDamage,
                mul(n(rate), Expr::TeamCount { summons_only }),
            ));
        }
    }
    define(scene, TEAM, team_props, 1, false)?;
    let mut refresh = vec![grant(TEAM, TeamAuraRecipients)];
    if t.back || b.traces.b3 {
        refresh.extend([grant(CRIT, SelfUnit), grant(CRIT, OwnedMemosprite)]);
    }
    if t.wars {
        if let Some(own) = team.input.member_traits.get(&scene.owner()) {
            for (&id, traits) in &team.input.member_traits {
                if traits.iter().any(|k| own.contains(k)) {
                    refresh.push(Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::AllyIncludingUnselectable(id),
                            ..TargetSelection::new(TargetSide::Friendly)
                        },
                        effects: vec![grant(SHARED, ContextTarget)],
                    });
                }
            }
        }
        let tune = each(vec![chord(ContextTarget, true)]);
        refresh.push(tune.clone());
        listen(scene, BattleEvent::ActionStart, None, vec![tune]);
    }
    refresh.push(when(has(FEVER, SelfUnit), vec![field(t.wars)]));
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        listen(scene, event, None, refresh.clone());
    }
    if !t.back && b.technique {
        refresh.push(Effect::Advance {
            fraction: 0.2,
            target: SelfUnit,
        });
        refresh.push(grant(SONG, TeamAuraRecipients));
        refresh.push(MOOD.set(min(
            n(if b.eidolons >= 2 { 70. } else { 50. }),
            add(MOOD.read(), n(6.)),
        )));
        if !t.wars && b.traces.b1 {
            refresh.push(chord(SelfUnit, false));
        }
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, refresh);
    for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
        listen(
            scene,
            event,
            None,
            vec![when(at_least(MEMBERS, 1.), vec![expose()])],
        );
    }
    let owner = scene.owner();
    let cleanup = [
        TEAM, SHARED, CHORD, ATTACK, CRIT, GUEST, SONG, USING, CHARGED, SUPPORT, ENCORE,
    ]
    .into_iter()
    .chain((b.eidolons >= 6).then_some(AI_LOCK))
    .map(revoke)
    .collect();
    listen(scene, BattleEvent::Death, Some(owner), cleanup);
    Ok(())
}
