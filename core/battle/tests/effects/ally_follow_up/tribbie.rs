//! 图鉴 encyclopedia-4.6.54-679438c4be1c / character_details / characters-013。
//! 后台缇宝 1403020301 仅取结界附伤与选人规则。合成面板不叠结界易伤。
//! 图鉴未明确附伤分类与重选时点。暂按 Direct 附伤，对照锁定一次和逐笔重选。
use super::*;
use battle_core::elements::{DamageElement, Element::Quantum, ElementProfile};
use BattleEvent::AfterAttack;
use TargetOrder::{HighestHp, HighestMaxHp, LowestHpRatio};

fn choose(order: TargetOrder, effect: Effect) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AttackTargets,
            count: Some(1),
            order,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![effect],
    }
}

fn mark(order: TargetOrder, amount: f64) -> Effect {
    choose(
        order,
        Effect::Energy {
            amount,
            target: Target::ContextTarget,
        },
    )
}

fn attack(effects: Vec<Effect>, response: Vec<Effect>) -> Scenario {
    let mut s = scene(effects);
    s.max_actions = 1;
    s.mechanics.triggers = vec![hook("hunter", AfterAttack, Some("ally"), response)];
    s
}

fn sweep() -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            count: Some(2),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(5., Target::ContextTarget); 2],
    }
}

#[test]
fn tribbies_additional_damage_compares_locking_once_with_reselecting_per_hit() {
    let extra = Effect::AdditionalDamage {
        scale: Scale::MaxHp,
        ratio: E::Constant { value: 0.12 },
        flat: E::Constant { value: 0. },
        element: DamageElement::Fixed { element: Quantum },
        attack_type: AttackType::Direct,
        can_crit: false,
        counts_as_hit: false,
        target: Target::ContextTarget,
    };
    let repeat = |effect| Effect::Repeat {
        count: E::Event {
            field: EventValue::TargetCount,
        },
        effects: vec![effect],
    };
    let mut s = attack(vec![sweep()], vec![]);
    s.waves[0][0].initial_hp = 960.;
    s.waves[0][1].initial_hp = 900.;
    for id in ["hunter", "a", "b", "c"] {
        s.mechanics.element_profiles.insert(
            id.into(),
            ElementProfile {
                damage_bonus: [(Quantum, 0.)].into(),
                resistance: [(Quantum, 0.)].into(),
            },
        );
    }
    // 两人各受两段 5。首笔 120 使 a 从 950 降到 830，只有重选时次笔才改打 890 的 b。
    for (response, hp_a, hp_b) in [
        (choose(HighestHp, repeat(extra.clone())), 710., 890.),
        (repeat(choose(HighestHp, extra)), 830., 770.),
    ] {
        s.mechanics.triggers[0].effects = vec![response];
        #[cfg(not(feature = "diagnostics"))]
        let r = simulate(&s, 7).unwrap();
        #[cfg(feature = "diagnostics")]
        let r = battle_core::diagnostics::simulate(&s, 7, true).unwrap();
        close(state(&r, "a").hp, hp_a);
        close(state(&r, "b").hp, hp_b);
        close(state(&r, "c").hp, 1000.);
        assert_eq!(r.actions, 1);
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            r.events
                .iter()
                .filter(|e| e.kind == "damage" && e.actor == "hunter")
                .map(|e| e.attack_type)
                .collect::<Vec<_>>(),
            [Some(AttackType::Direct); 2]
        );
    }
}

#[test]
fn current_hp_maximum_hp_and_health_ratio_choose_different_units() {
    // 反击王按生命上限选人。c 的生命比例最高，d 的生命比例最低。
    let mut s = attack(
        vec![damage(10., Target::AllEnemies)],
        vec![
            mark(HighestHp, 1.),
            mark(HighestMaxHp, 2.),
            mark(LowestHpRatio, 4.),
        ],
    );
    s.waves[0].push(unit("d", 1.));
    for (enemy, (hp, max)) in
        s.waves[0]
            .iter_mut()
            .zip([(910., 1200.), (810., 2000.), (310., 310.), (60., 500.)])
    {
        enemy.initial_hp = hp;
        enemy.stats.max_hp = max;
    }
    let r = simulate(&s, 7).unwrap();
    for (id, energy) in [("a", 1.), ("b", 2.), ("c", 0.), ("d", 4.)] {
        close(state(&r, id).energy, energy);
    }
}

#[test]
fn formation_breaks_ties_and_both_listeners_keep_the_outer_frozen_prefix() {
    let strike = |slot| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(10., Target::ContextTarget)],
    };
    // 先打 b 再打 a，自己也受到伤害。收尾中攻击者临时追加 c，队友另开一次独立攻击。
    let mut s = attack(
        vec![strike(1), strike(0), damage(1., Target::SelfUnit)],
        vec![
            Effect::AttackInstance {
                effects: vec![strike(2)],
            },
            mark(HighestHp, 2.),
        ],
    );
    s.waves[0][2].stats.max_hp = 1500.;
    s.waves[0][2].initial_hp = 1500.;
    s.mechanics.triggers.insert(
        0,
        hook(
            "ally",
            AfterAttack,
            Some("ally"),
            vec![damage(1., Target::AllEnemies), mark(HighestHp, 1.)],
        ),
    );
    s.mechanics.triggers.push(hook(
        "ally",
        AfterAttack,
        Some("hunter"),
        vec![mark(HighestHp, 4.)],
    ));
    let r = simulate(&s, 7).unwrap();
    close(state(&r, "a").energy, 3.);
    close(state(&r, "b").energy, 0.);
    close(state(&r, "c").energy, 4.);
    close(state(&r, "ally").energy, 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn strict_draws_exclude_missed_dead_and_forbidden_targets_and_skip_empty_pools() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let play = |s: &Scenario, target: Option<&str>| -> Result<BattleResult, String> {
        let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
        let draws: Vec<_> = target
            .into_iter()
            .map(|id| {
                json!({
                    "step":1, "actor":"hunter", "action":"strike",
                    "result":{"kind":"formation","target":id}
                })
            })
            .collect();
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":[
                {"point":"insert","choice":{"kind":"skip"}},
                {"point":"normal_turn","choice":{"kind":"action","actor":"ally","action":"strike"}}
            ], "random_outcomes":draws
        }))
        .unwrap();
        Ok(replay(&file, 42, &script)?.battle_result().clone())
    };
    let mut s = attack(vec![sweep()], vec![mark(TargetOrder::Random, 8.)]);
    assert!(play(&s, Some("c"))
        .unwrap_err()
        .contains("illegal formation target"));
    close(state(&play(&s, Some("a")).unwrap(), "a").energy, 8.);

    // a 上限最高但已死，b 先入选再被禁选。c 尚可选，却从未被命中。
    s.waves[0][0].stats.max_hp = 2000.;
    s.waves[0][0].initial_hp = 5.;
    let lock = s
        .register_status(
            "status 1 lock 4.7\ncontrol turns=1 target",
            Target::ContextTarget,
        )
        .unwrap();
    s.mechanics.triggers[0].effects = vec![
        mark(HighestMaxHp, 3.),
        choose(HighestHp, lock),
        mark(HighestHp, 4.),
        mark(TargetOrder::Random, 8.),
    ];
    let r = play(&s, None).unwrap();
    assert!(!state(&r, "a").alive);
    close(state(&r, "b").energy, 3.);
    close(state(&r, "c").energy, 0.);
}

#[test]
fn only_direct_after_attack_callbacks_on_the_attackers_side_can_select_recipients() {
    for (owner, event) in [
        ("ally", BattleEvent::Hit),
        ("hunter", BattleEvent::AttackSegmentEnd),
        ("ally", BattleEvent::EnergyGained),
        ("hunter", BattleEvent::EnergyGained),
        ("a", AfterAttack),
    ] {
        let mut s = attack(
            vec![sweep()],
            vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
        );
        s.mechanics
            .triggers
            .push(hook(owner, event, None, vec![mark(HighestHp, 1.)]));
        let error = simulate(&s, 7).unwrap_err();
        assert!(
            error.contains("attack_targets requires a direct after_attack"),
            "{owner} {event:?}: {error}"
        );
    }
}

#[test]
fn talent_selects_own_completed_hits_and_rejects_friendly_or_unrelated_scopes() {
    let text = "talent 1 focus front 4.7
buff mark damage_bonus 0.1
on after_attack
    targets opposing attack_targets highest_hp count=1
        stack_selected mark
    end
end";
    let mut s = attack(vec![sweep()], vec![]);
    s.waves[0][0].initial_hp = 400.;
    TalentTemplate::compile(text, 1)
        .unwrap()
        .install(&mut s, "ally")
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, "b").modifiers[0].id, "cw/focus/ally/mark");
    for other in ["a", "c"] {
        assert!(state(&r, other).modifiers.is_empty());
    }
    assert!(
        TalentTemplate::compile(&text.replace("opposing", "friendly"), 1)
            .unwrap_err()
            .contains("invalid target selection")
    );
    assert!(
        TalentTemplate::compile(&text.replace("after_attack", "turn_start"), 1)
            .unwrap_err()
            .contains("requires on after_attack")
    );
}
