use super::*;

const RECEIVED: ModifierKey = ModifierKey::new("cyrene.received");
const FIRST_STORY: ModifierKey = ModifierKey::new("cyrene.first_story");
pub(super) const FOREVER: ModifierKey = ModifierKey::new("cyrene.forever");

fn dance(input: &CharacterBuild, story: bool, mut effects: Vec<Effect>) -> Action {
    let ratio = 0.06 * f64::from(4 + input.levels.memosprite_skill + u8::from(input.eidolons >= 3));
    let mut hits = Expr::TargetVariable {
        key: CONTRIBUTORS.into(),
        target: MemospriteOwner,
        default: 0.,
    };
    if story && input.eidolons >= 1 {
        hits = add(hits, n(12.));
        effects.push(Effect::UltimateResource {
            target: MemospriteOwner,
            amount: n(6.),
        });
    }
    if story && input.eidolons >= 6 {
        effects.push(Effect::Conditional {
            condition: has(FIRST_STORY, SelfUnit),
            then_effects: vec![Effect::Advance {
                target: Target::AllAllies,
                fraction: 0.24,
            }],
            else_effects: vec![
                apply(FIRST_STORY, SelfUnit),
                apply(DEF_DOWN, Target::EnemyAuraRecipients),
            ],
        });
    }
    effects.extend(hit(input, AllEnemies, n(ratio), 10.));
    let bonus = if input.eidolons >= 4 {
        add(n(ratio), mul(n(0.06), stacks(DANCES, SelfUnit)))
    } else {
        n(ratio)
    };
    effects.push(when(
        at_least(hits.clone(), 1.),
        vec![Effect::DynamicBounce {
            hits,
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: hit(input, ContextTarget, bonus, 5. / 3.),
        }],
    ));
    if input.eidolons >= 4 {
        effects.push(apply(DANCES, SelfUnit));
    }
    action(
        if story { STORY_ATTACK } else { MEMO_ULTIMATE },
        ActionKind::Skill,
        effects,
    )
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let ids = team.base_ids();
    let id = scene.next_memosprite_id();
    let cast = blessings::on_cast(scene, input, ids);
    let mut grant = cast.clone();
    grant.extend(blessings::grant(scene, input, AbilityTarget, ids));
    if input.eidolons >= 2 {
        grant.push(when(
            not(has(RECEIVED, AbilityTarget)),
            vec![
                apply(RECEIVED, AbilityTarget),
                Effect::SetDynamicValue {
                    target: MemospriteOwner,
                    key: BLESSED.into(),
                    value: add(BLESSED.read_or(0.), n(1.)),
                },
            ],
        ));
    }
    // 两个分组各加一次 DamageCarry / 300。永久与一次性祝福命中后各扣回八分。
    let weights = scene
        .participants()
        .filter(|(i, _)| scene.ally_row(*i) == BattleRow::Front)
        .map(|(_, unit)| {
            let carry = team
                .input
                .scores
                .get(&unit.id)
                .map(|v| v.damage_carry)
                .or_else(|| team.damage_carry.get(&unit.id).copied().flatten())
                .unwrap_or_default();
            let base = match ids.get(&unit.id).copied() {
                Some(1402 | 1404 | 1405 | 1410) => 8.,
                Some(1403 | 1406..=1408 | 1412 | 1413 | 8007 | 8008) => 10.,
                Some(1409 | 1414) => 0.01,
                Some(BASE_ID) => 0.,
                _ if carry >= 10. => 5.,
                _ => 0.01,
            };
            (unit.id, base + 2. * (carry / 300.).clamp(0., 1.))
        })
        .collect();
    let actions = vec![
        action(MEMO_SKILL, ActionKind::Skill, grant),
        dance(input, false, cast.clone()),
        dance(input, true, cast),
    ];
    for key in [RECEIVED, FIRST_STORY, FOREVER] {
        define(scene, key, 1, vec![])?;
    }
    let mut stats = scene.unit().stats.clone();
    stats.speed = 0.;
    stats.max_hp = 0.;
    stats.taunt = 100.;
    stats.attack = 0.;
    stats.defense = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.damage_bonus = 0.;
    stats.healing_bonus = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;
    let inherited = [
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
        ratio: 1.,
    })
    .collect();
    let mut triggers = Vec::new();
    let mut listen = |event, subject: Option<UnitId>, effects| {
        triggers.push(Trigger {
            subject: subject.map(Into::into),
            ..Trigger::new(id, event, effects)
        });
    };
    if input.eidolons >= 6 {
        for event in [
            BattleEvent::WaveStart,
            BattleEvent::EnemyEntered,
            BattleEvent::Revive,
            BattleEvent::EnemyPhaseChanged,
        ] {
            listen(
                event,
                None,
                vec![when(
                    has(FIRST_STORY, SelfUnit),
                    vec![apply(DEF_DOWN, Target::EnemyAuraRecipients)],
                )],
            );
        }
    }
    let mut sprite = scene.register_memosprite(
        id,
        stats,
        actions,
        BattlePosition::Beyond,
        inherited,
        triggers,
    )?;
    sprite.extra_turns_only();
    sprite.set_blessing_actions(
        MEMO_SKILL.name(),
        weights,
        [FOREVER.name(), blessings::ROMANCE.name()],
        STORY_ATTACK.name(),
    );
    Ok(())
}
