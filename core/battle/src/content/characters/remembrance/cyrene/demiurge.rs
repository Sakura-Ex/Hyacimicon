use super::*;

const RECEIVED: &str = "cyrene.received";
const FIRST_STORY: &str = "cyrene.first_story";
const AUTO_ATTACK: &str = "cyrene.auto_attack";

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
            else_effects: vec![apply(FIRST_STORY, SelfUnit), apply(DEF_DOWN, AllEnemies)],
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
    ids: &BTreeMap<String, u32>,
) -> Result<(), String> {
    let owner = &input.owner;
    let id = format!("{owner}/cyrene");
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
    // 自动选择优先尚可获得收益的祝福。临时祝福消失后重新开放选招。
    grant.push(apply(AUTO_ATTACK, SelfUnit));
    let weights: BTreeMap<String, f64> = scene
        .participants()
        .filter(|(i, _)| scene.ally_row(*i) == BattleRow::Front)
        .map(|(_, unit)| {
            let weight = match ids.get(&unit.id).copied() {
                Some(1402) => 8.,
                // 4.8 GameCoreConstValue 的 ForeverEffectChrysos 包含赛飞儿和遐蝶。
                Some(1403 | 1406..=1408) => 2.,
                Some(1409 | 1414) => 0.01,
                _ if unit.id == *owner => 0.,
                _ => 1.,
            };
            (unit.id.clone(), weight)
        })
        .collect();
    let preferred = weights
        .iter()
        .filter(|(unit, _)| *unit != owner)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(unit, _)| unit.clone());
    let actions = vec![
        action(MEMO_SKILL, ActionKind::Skill, grant),
        dance(input, false, cast.clone()),
        dance(input, true, cast),
    ];
    if scene.memosprite_conflict(&id) {
        return Err(format!("conflicting Demiurge for {owner}"));
    }
    for key in [RECEIVED, FIRST_STORY, AUTO_ATTACK] {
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
    scene
        .element_profile(owner)
        .ok_or("missing Cyrene element")?;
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
    let mut listen = |event, subject: Option<&str>, effects| {
        triggers.push(Trigger {
            owner: id.clone(),
            event,
            subject: subject.map(str::to_owned),
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects,
        });
    };
    if let Some(unit) = preferred {
        let refresh = match ids.get(&unit).copied() {
            Some(1402) => Some("cyrene.romance"),
            Some(1403 | 1406..=1409 | 1414) => None,
            _ => Some("cyrene.normal"),
        };
        if let Some(key) = refresh {
            listen(
                BattleEvent::ActionEnd,
                Some(&unit),
                vec![when(
                    not(has(key, EventSource)),
                    vec![remove(AUTO_ATTACK, SelfUnit)],
                )],
            );
        }
    } else {
        listen(
            BattleEvent::MemospriteEnter,
            Some(&id),
            vec![apply(AUTO_ATTACK, SelfUnit)],
        );
    }
    if input.eidolons >= 6 {
        for event in [
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
            BattleEvent::EnemyPhaseChanged,
        ] {
            listen(
                event,
                None,
                vec![when(
                    has(FIRST_STORY, SelfUnit),
                    vec![apply(DEF_DOWN, AllEnemies)],
                )],
            );
        }
    }
    let mut sprite = scene.register_memosprite(
        "cyrene",
        stats,
        actions,
        BattlePosition::Beyond,
        inherited,
        triggers,
    )?;
    sprite.extra_turns_only();
    sprite.set_blessing_actions(MEMO_SKILL, weights, AUTO_ATTACK, STORY_ATTACK);
    Ok(())
}
