//! 固定最容易分歧的声明、预告和结算时点。
use super::*;
use crate::elements::{DamageElement, Element};
use crate::model::{
    Action, AxisScope, BreakDamage, Condition, EffectKind, Scale, TargetOrder, TargetPattern,
};

fn hit(target: Target) -> Effect {
    Effect::FixedDamage { target }
}

fn energy(target: Target) -> Effect {
    Effect::Energy { amount: 1., target }
}

fn selected(selection: TargetSelection, effect: Effect) -> Effect {
    Effect::WithTargets {
        selection,
        effects: vec![effect],
    }
}

fn pattern(effects: Vec<Effect>) -> Option<TargetPattern> {
    Action::insert_effects("test", effects).target_pattern()
}

fn analyze(effect: &Effect) -> ActionTargets {
    ActionTargets::analyze(std::slice::from_ref(effect))
}

#[test]
fn zero_hits_and_zero_toughness_have_different_frame_boundaries() {
    let damage = Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.,
        flat: 0.,
        hits: 0,
        can_crit: true,
        target: Target::AbilityTarget,
    };
    let toughness = Effect::DynamicElementalToughness {
        amount: Expression::Constant { value: 1. },
        hits: 0,
        element: Element::Fire,
        ignore_weakness: 0.,
        efficiency: 1.,
        super_break: None,
        break_damage: BreakDamage {
            level_multiplier: 1.,
            break_effect: 0.,
            stance_unit: 1.,
        },
        target: Target::AbilityTarget,
    };
    assert!(damage.semantics().starts_attack());
    assert!(!toughness.semantics().starts_attack());
    for effect in [damage, toughness] {
        assert!(!effect.can_follow_attack(&Mechanics::default()));
        assert_eq!(effect.semantics().direct_attack_target(), None);
        assert!(!effect.semantics().uses_primary_now());
        let targets = analyze(&effect).enemy;
        assert!(
            !targets.cast && !targets.requires_primary() && !targets.tauntable() && !targets.area
        );
    }
}

#[test]
fn a_borrowed_panel_delays_the_first_read_but_keeps_the_direct_target() {
    let damage = |source, additional| Effect::DynamicElationDamage {
        source,
        additional,
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        ratio: Expression::Constant { value: 1. },
        target: Target::AbilityTarget,
    };
    let own = damage(None, false);
    let borrowed = damage(Some(Target::EventSource), false);
    let extra = damage(Some(Target::EventSource), true);
    assert!(own.semantics().uses_primary_now());
    assert!(!borrowed.semantics().uses_primary_now());
    assert_eq!(
        borrowed.semantics().direct_attack_target(),
        Some(Target::AbilityTarget)
    );
    assert!(borrowed.semantics().starts_attack());
    assert_eq!(extra.semantics().direct_attack_target(), None);
    assert!(!extra.semantics().starts_attack());
    assert!(!extra.can_follow_attack(&Mechanics::default()));
    for effect in [own, borrowed, extra] {
        let enemy = analyze(&effect).enemy;
        assert!(enemy.requires_primary() && enemy.tauntable() && enemy.cast);
        assert!(!enemy.area);
    }
}

#[test]
fn independent_damage_and_additional_damage_have_different_area_and_frame_rules() {
    let amount = Expression::Constant { value: 1. };
    let target = Target::AllEnemies;
    let independent = Effect::TrueDamage {
        amount: amount.clone(),
        target,
    };
    let extra = Effect::DerivedDamage {
        source: Target::SelfUnit,
        amount,
        final_formula: crate::model::FinalFormulaType::Default,
        target,
    };
    assert!(independent.can_follow_attack(&Mechanics::default()));
    assert!(!analyze(&independent).enemy.area);
    assert!(!extra.can_follow_attack(&Mechanics::default()));
    assert!(analyze(&extra).enemy.area);
    for effect in [independent, extra] {
        assert!(!effect.semantics().starts_attack());
        assert!(analyze(&effect).enemy.cast);
        assert_eq!(pattern(vec![effect]), Some(TargetPattern::All));
    }
}

#[test]
fn only_the_first_node_is_previewed_and_separate_attacks_do_not_extend_the_parent() {
    let effects = vec![energy(Target::SelfUnit), hit(Target::AbilityTarget)];
    let independent = Effect::AttackInstance {
        effects: effects.clone(),
    };
    let segment = Effect::AttackSegment { effects };
    assert!(independent.can_follow_attack(&Mechanics::default()));
    assert!(!segment.can_follow_attack(&Mechanics::default()));
    for effect in [independent, segment] {
        assert!(!effect.semantics().uses_primary_now());
        assert!(analyze(&effect).enemy.requires_primary());
    }
    let first = Effect::AttackSegment {
        effects: vec![hit(Target::AbilityTarget)],
    };
    assert!(first.semantics().uses_primary_now());
    let nested = Effect::AttackInstance {
        effects: vec![first],
    };
    assert!(!nested.semantics().uses_primary_now());
}

#[test]
fn ordinary_casts_intersect_conditional_targets_but_preparation_collects_both() {
    let conditional = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![hit(Target::AbilityTarget)],
        else_effects: vec![hit(Target::AllEnemies)],
    };
    let outer = Effect::AttackInstance {
        effects: vec![conditional],
    };
    assert!(!outer.semantics().uses_primary_now());
    let ordinary = analyze(&outer).enemy;
    assert!(!ordinary.requires_primary() && !ordinary.tauntable());
    assert!(ordinary.cast && ordinary.area);
    assert_eq!(pattern(vec![outer.clone()]), None);
    let prepare = Effect::PrepareSkill {
        max_uses_per_turn: 1,
        count_free_sp: false,
    };
    let prepared = ActionTargets::analyze(&[prepare, outer]).enemy;
    assert!(prepared.requires_primary() && prepared.tauntable() && prepared.cast && prepared.area);
}

#[test]
fn modifier_outcomes_keep_receiver_context_and_resisted_is_optional() {
    let modifier = Effect::ApplyModifier {
        id: "mark".into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
        options: Box::new(ModifierOptions {
            on_success: vec![hit(Target::ContextTarget)],
            on_resisted: vec![Effect::AttackSegment {
                effects: vec![hit(Target::AbilityTarget)],
            }],
            on_failure: vec![energy(Target::ContextTarget)],
            ..Default::default()
        }),
    };
    let node = modifier.semantics();
    assert_eq!(node.support_target(), Some(Target::AllEnemies));
    assert_eq!(
        node.children()
            .flatten()
            .map(Effect::kind)
            .collect::<Vec<_>>(),
        [
            EffectKind::FixedDamage,
            EffectKind::AttackSegment,
            EffectKind::Energy
        ]
    );
    let enemy = analyze(&modifier).enemy;
    assert!(enemy.area && enemy.cast);
    assert!(!enemy.requires_primary() && !enemy.tauntable());
    assert!(!modifier.can_follow_attack(&Mechanics::default()));
    let prepare = Effect::PrepareSkill {
        max_uses_per_turn: 1,
        count_free_sp: false,
    };
    assert!(ActionTargets::analyze(&[prepare, modifier])
        .enemy
        .requires_primary());
}

#[test]
fn a_zero_repeat_is_still_visible_to_declarations_and_attack_completion() {
    let skipped = Effect::Repeat {
        count: Expression::Constant { value: 0. },
        effects: vec![hit(Target::AbilityTarget)],
    };
    assert_eq!(skipped.semantics().children().flatten().count(), 1);
    assert!(!skipped.can_follow_attack(&Mechanics::default()));
    assert!(!analyze(&skipped).enemy.requires_primary());
    let volley = Effect::PreselectedVolley {
        count: Expression::Constant { value: 0. },
        opening: vec![hit(Target::AllEnemies)],
        effects: vec![hit(Target::AbilityTarget)],
    };
    let enemy = analyze(&volley).enemy;
    assert!(enemy.cast && enemy.area);
    assert!(!enemy.requires_primary());
}

#[test]
fn current_axis_advances_are_batchable_but_next_turn_changes_only_support() {
    let target = Target::ContextTarget;
    let fraction = 0.25;
    for effect in [
        Effect::MakeTargetReady { target },
        Effect::SetActionDistance {
            fraction: Expression::Constant { value: fraction },
            target,
        },
        Effect::Advance { fraction, target },
        Effect::AdvanceByTurn { fraction, target },
        Effect::AdvanceAxes {
            fraction,
            target,
            scope: AxisScope::All,
        },
        Effect::AdvanceWithSummons {
            target,
            excluded: vec![],
            after: None,
        },
    ] {
        assert_eq!(effect.semantics().batch_advance_target(), Some(target));
        assert_eq!(effect.semantics().support_target(), Some(target));
    }
    for effect in [
        Effect::AdvanceNext { fraction, target },
        Effect::SetNextTurnDistance {
            ratio: Expression::Constant { value: fraction },
            target,
        },
    ] {
        assert_eq!(effect.semantics().batch_advance_target(), None);
        assert_eq!(effect.semantics().support_target(), Some(target));
    }
    let direct = Effect::Advance {
        fraction,
        target: Target::SelfUnit,
    };
    assert_eq!(
        direct.semantics().batch_advance_target(),
        Some(Target::SelfUnit)
    );
}

#[test]
fn declared_patterns_keep_side_and_primary_independent_of_actual_hit_count() {
    use TargetPattern::{All, Blast, Single};
    for shape in [Single, Blast, All] {
        let enemy = selected(
            shape.selection(TargetSide::Opposing),
            hit(Target::ContextTarget),
        );
        let team = selected(
            shape.selection(TargetSide::Friendly),
            energy(Target::ContextTarget),
        );
        let enemy_plan = analyze(&enemy);
        let team_plan = analyze(&team);
        assert_eq!(enemy_plan.enemy.requires_primary(), shape != All);
        assert_eq!(enemy_plan.enemy.tauntable(), shape == Single);
        assert_eq!(enemy_plan.enemy.area, shape == All);
        assert!(enemy_plan.enemy.cast);
        assert_eq!(
            enemy_plan.primary_side(),
            Ok((shape != All).then_some(TargetSide::Opposing))
        );
        assert_eq!(enemy.semantics().uses_primary_now(), shape != All);
        assert_eq!(
            team_plan.primary_side(),
            Ok((shape != All).then_some(TargetSide::Friendly))
        );
        assert!(!team_plan.enemy.requires_primary() && !team_plan.enemy.cast);
        assert!(!team.semantics().uses_primary_now());
        assert_eq!(pattern(vec![enemy]), Some(shape));
        assert_eq!(pattern(vec![team]), Some(shape));
    }
}

#[test]
fn a_conditional_ally_center_survives_enemy_area_damage_and_skips_dead_branches() {
    for shape in [TargetPattern::Single, TargetPattern::Blast] {
        let friendly =
            shape.with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
        let mut action = Action::insert_effects(
            "mixed",
            vec![Effect::AttackInstance {
                effects: vec![Effect::Conditional {
                    condition: Condition::HasLivingEnemy,
                    then_effects: vec![friendly.clone()],
                    else_effects: vec![],
                }],
            }],
        );
        action.kind = crate::model::ActionKind::Skill;
        assert!(action.targets_friendly_primary());
        assert_eq!(action.target_pattern(), Some(shape));
        action.effects.insert(0, hit(Target::AllEnemies));
        let declared = ActionTargets::analyze(&action.effects);
        assert_eq!(declared.primary_side(), Ok(Some(TargetSide::Friendly)));
        assert!(declared.enemy.area);
        assert!(!declared.enemy.requires_primary() && !action.binds_enemy_at_cast());
        assert_eq!(action.target_pattern(), Some(TargetPattern::All));
        action.effects = vec![Effect::Repeat {
            count: Expression::Constant { value: 0. },
            effects: vec![friendly],
        }];
        assert!(!action.targets_friendly_primary());
        assert_eq!(action.target_pattern(), None);
    }
}
#[test]
fn only_a_new_selection_window_can_change_the_primary_side() {
    let ally = TargetPattern::Single
        .with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
    let enemy =
        TargetPattern::Single.with_effects(TargetSide::Opposing, vec![hit(Target::ContextTarget)]);
    let both = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![ally.clone()],
        else_effects: vec![enemy.clone()],
    };
    assert_eq!(
        analyze(&both).primary_side(),
        Err("conflicting primary target sides")
    );
    assert_eq!(pattern(vec![both]), None);
    let next = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let split = ActionTargets::analyze(&[ally.clone(), next.clone(), enemy.clone()]);
    assert_eq!(split.primary_side(), Ok(Some(TargetSide::Friendly)));
    let swapped = ActionTargets::analyze(&[enemy, next, ally]);
    assert_eq!(
        swapped.primary_side(),
        Err("conflicting primary target sides")
    );
}

#[test]
fn fixed_repeats_reuse_the_previous_center_without_expanding_the_body() {
    let friends = TargetPattern::Blast
        .with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
    let pick = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let repeat = |value, effects| Effect::Repeat {
        count: Expression::Constant { value },
        effects,
    };
    let body = vec![friends.clone(), pick.clone()];
    let friendly = Ok(Some(TargetSide::Friendly));
    assert_eq!(analyze(&repeat(0., body.clone())).primary_side(), Ok(None));
    assert_eq!(analyze(&repeat(1., body.clone())).primary_side(), friendly);
    let nested = repeat(10_000., vec![repeat(10_000., body)]);
    assert_eq!(
        analyze(&nested).primary_side(),
        Err("conflicting primary target sides")
    );
    assert_eq!(pattern(vec![nested]), None);

    // 首轮回能指向友方中心。再执行时，它作用于上轮留下的敌方单体。
    let support = vec![energy(Target::AbilityTarget), pick];
    assert_eq!(
        pattern(vec![friends.clone(), repeat(1., support.clone())]),
        None
    );
    let action = vec![friends, repeat(2., support)];
    assert_eq!(ActionTargets::analyze(&action).primary_side(), friendly);
    assert_eq!(pattern(action), Some(TargetPattern::Single));
}

#[test]
fn optional_repeats_keep_the_path_that_skips_reselection() {
    let pick = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let friends = TargetPattern::Single
        .with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
    let enemies =
        TargetPattern::Single.with_effects(TargetSide::Opposing, vec![hit(Target::ContextTarget)]);
    for optional in [
        Effect::Repeat {
            count: Expression::Instance {
                target: Target::SelfUnit,
            },
            effects: vec![pick.clone()],
        },
        Effect::RepeatWhile {
            condition: Condition::HasLivingEnemy,
            max_count: Some(Expression::Constant { value: 1. }),
            effects: vec![pick],
        },
    ] {
        let targets = ActionTargets::analyze(&[friends.clone(), optional, enemies.clone()]);
        assert!(targets.may_reselect());
        assert_eq!(
            targets.primary_side(),
            Err("conflicting primary target sides")
        );
    }
}

#[test]
fn fixed_ally_and_team_support_do_not_override_an_enemy_center() {
    let mut fixed = TargetPattern::Single.selection(TargetSide::Friendly);
    fixed.area = TargetArea::Ally(crate::model::UnitId(1));
    let action = Action::insert_effects(
        "enemy",
        vec![
            selected(fixed, energy(Target::ContextTarget)),
            energy(Target::AllAllies),
            TargetPattern::Blast
                .with_effects(TargetSide::Opposing, vec![hit(Target::ContextTarget)]),
        ],
    );
    assert!(!action.targets_friendly_primary());
    assert!(ActionTargets::analyze(&action.effects)
        .enemy
        .requires_primary());
    assert_eq!(action.target_pattern(), Some(TargetPattern::Blast));
}

#[test]
fn conditional_and_party_selections_keep_their_own_primary_requirements() {
    let next = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let direct = hit(Target::AbilityTarget);
    let split = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![next.clone(), direct.clone()],
        else_effects: vec![direct.clone()],
    };
    // 两个分支都接受起手点名，只有一个分支依赖起手目标。
    let plan = analyze(&split).enemy;
    assert!(plan.accepts_primary() && !plan.requires_primary() && !plan.tauntable());
    let party = Effect::ChoosePartyMember {
        effects: vec![energy(Target::ContextTarget)],
    };
    // 选队员只绑定 ContextTarget，后面的直接攻击仍需要起手目标。
    let plan = ActionTargets::analyze(&[party, direct.clone(), next, direct]).enemy;
    assert!(plan.requires_primary() && plan.tauntable());
}

#[test]
fn a_shared_hit_uses_only_the_paths_that_still_hold_the_opening_center() {
    let prepare = Effect::PrepareSkill {
        max_uses_per_turn: 1,
        count_free_sp: false,
    };
    let select = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let primary = hit(Target::AbilityTarget);
    for (taken, skipped, required, prepared) in [
        (vec![select.clone()], vec![select.clone()], false, false),
        (vec![select.clone()], vec![], false, true),
        (vec![primary.clone(), select.clone()], vec![], true, true),
        (vec![], vec![], true, true),
    ] {
        let branch = Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: taken,
            else_effects: skipped,
        };
        let effects = [branch, primary.clone()];
        let plan = ActionTargets::analyze(&effects);
        assert!(plan.enemy.accepts_primary());
        assert_eq!(plan.enemy.requires_primary(), required);
        assert_eq!(plan.enemy.tauntable(), required);
        let inputs = [
            prepare.clone(),
            Effect::AttackInstance {
                effects: effects.to_vec(),
            },
        ];
        assert_eq!(
            ActionTargets::analyze(&inputs).enemy.requires_primary(),
            prepared
        );
    }
}

#[test]
fn an_enemy_center_after_a_branch_is_independent_only_when_all_paths_reselect() {
    let ally = TargetPattern::Blast
        .with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
    let enemy =
        TargetPattern::Single.with_effects(TargetSide::Opposing, vec![hit(Target::ContextTarget)]);
    let choose = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let split = |other| {
        ActionTargets::analyze(&[
            ally.clone(),
            Effect::Conditional {
                condition: Condition::HasLivingEnemy,
                then_effects: vec![choose.clone()],
                else_effects: other,
            },
            enemy.clone(),
        ])
    };
    assert_eq!(
        split(vec![choose.clone()]).primary_side(),
        Ok(Some(TargetSide::Friendly))
    );
    assert_eq!(
        split(vec![]).primary_side(),
        Err("conflicting primary target sides")
    );
}

#[test]
fn ability_support_follows_the_friendly_center_until_the_next_enemy_segment() {
    let friends = TargetPattern::Blast
        .with_effects(TargetSide::Friendly, vec![energy(Target::ContextTarget)]);
    let primary = energy(Target::AbilityTarget);
    // 同一个友方选人窗口包含扩散和单体，只有对敌效果才享有优先级。
    for mut effects in [
        vec![friends.clone(), primary.clone()],
        vec![primary.clone(), friends.clone()],
    ] {
        assert_eq!(pattern(effects.clone()), None);
        effects.push(hit(Target::AllEnemies));
        assert_eq!(pattern(effects), Some(TargetPattern::All));
    }
    let split = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    assert_eq!(
        pattern(vec![friends, split, primary]),
        Some(TargetPattern::Single)
    );
}

#[test]
fn opposing_modifiers_keep_their_range_beside_support_but_mix_with_other_enemy_ranges() {
    let mark = |target| Effect::AddModifier {
        id: "mark".into(),
        stacks: Expression::Constant { value: 1. },
        target,
    };
    for shape in [
        TargetPattern::Single,
        TargetPattern::Blast,
        TargetPattern::All,
    ] {
        let enemy = shape.with_effects(TargetSide::Opposing, vec![mark(Target::ContextTarget)]);
        let support = energy(Target::SelfUnit);
        assert_eq!(pattern(vec![enemy.clone(), support.clone()]), Some(shape));
        assert_eq!(pattern(vec![support, enemy.clone()]), Some(shape));
        let declared = analyze(&enemy).enemy;
        assert!(declared.cast);
        assert!(!declared.area);
        assert_eq!(declared.requires_primary(), shape != TargetPattern::All);
        if shape != TargetPattern::All {
            assert_eq!(pattern(vec![enemy, hit(Target::AllEnemies)]), None);
        }
    }
    assert_eq!(
        pattern(vec![mark(Target::AllEnemies), energy(Target::SelfUnit)]),
        Some(TargetPattern::All)
    );
    assert_eq!(
        pattern(vec![mark(Target::SelfUnit), energy(Target::AllAllies)]),
        None
    );
}

#[test]
fn bounce_volley_random_draws_and_unbounded_group_are_distinct() {
    let bounce = Effect::DynamicBounce {
        hits: Expression::Constant { value: 3. },
        selection: BounceSelection::BoundFirst,
        repeat_factor: 1.,
        effects: vec![hit(Target::ContextTarget)],
    };
    let volley = Effect::PreselectedVolley {
        count: Expression::Constant { value: 3. },
        opening: vec![],
        effects: vec![hit(Target::ContextTarget)],
    };
    let mut random = TargetSelection::new(TargetSide::Opposing);
    random.order = TargetOrder::Random;
    random.count = Some(3);
    let draw = selected(random, hit(Target::ContextTarget));
    assert!(bounce.semantics().uses_primary_now());
    assert!(!volley.semantics().uses_primary_now());
    for effect in [bounce, volley, draw] {
        assert!(!analyze(&effect).enemy.area);
        assert_eq!(pattern(vec![effect]), None);
    }
    let group = selected(
        TargetSelection::new(TargetSide::Opposing),
        hit(Target::ContextTarget),
    );
    assert!(analyze(&group).enemy.area);
    assert_eq!(
        pattern(vec![group, energy(Target::SelfUnit)]),
        Some(TargetPattern::All)
    );
}

#[test]
fn matching_branches_bind_before_cast_but_not_before_the_condition_runs() {
    let conditional = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![hit(Target::AbilityTarget)],
        else_effects: vec![Effect::DotAttack {
            element: Element::Wind,
            ratio: 1.,
            target: Target::AbilityTarget,
        }],
    };
    let enemy = analyze(&conditional).enemy;
    assert!(enemy.requires_primary() && enemy.tauntable() && enemy.cast);
    assert!(!conditional.semantics().uses_primary_now());
    assert_eq!(pattern(vec![conditional]), Some(TargetPattern::Single));
}

#[test]
fn empty_selection_uses_the_outer_group_while_a_named_recipient_replaces_it() {
    let outer = TargetSelection::new(TargetSide::Opposing);
    let empty = Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        condition: Condition::HasLivingEnemy,
        effects: vec![energy(Target::ContextTarget)],
        empty_effects: vec![hit(Target::ContextTarget)],
    };
    let group = selected(outer, empty);
    assert!(analyze(&group).enemy.area);
    assert_eq!(pattern(vec![group]), Some(TargetPattern::All));

    let named = Effect::WithNamedTarget {
        key: "bound".into(),
        effects: vec![hit(Target::ContextTarget)],
        empty_effects: vec![],
    };
    let group = selected(outer, named);
    assert!(!analyze(&group).enemy.area);
    assert_eq!(pattern(vec![group]), None);
}

#[test]
fn manual_scoring_only_binds_a_top_level_segment() {
    let scoring = Effect::WithScoredEnemy {
        key: "score".into(),
        manual: true,
        effects: vec![hit(Target::ContextTarget)],
    };
    assert!(analyze(&scoring).enemy.requires_primary());
    assert!(!scoring.semantics().uses_primary_now());
    let nested = Effect::AttackSegment {
        effects: vec![scoring],
    };
    assert!(!analyze(&nested).enemy.requires_primary());
}

#[test]
fn a_joint_range_of_independent_instances_can_follow_the_parent_attack() {
    let isolated = Effect::JointAttack {
        effects: vec![Effect::AttackInstance {
            effects: vec![hit(Target::AbilityTarget)],
        }],
    };
    assert!(isolated.can_follow_attack(&Mechanics::default()));
    assert!(analyze(&isolated).enemy.requires_primary());
}

#[test]
fn excessive_depth_defers_completion_to_the_execution_error() {
    let mut nested = energy(Target::SelfUnit);
    for _ in 0..64 {
        nested = Effect::WithDamageTag {
            tag: 1,
            effects: vec![nested],
        };
    }
    assert!(!nested.can_follow_attack(&Mechanics::default()));
}

#[test]
fn declarations_keep_empty_branches_and_skipped_loop_guards() {
    let skipped = Effect::RepeatWhile {
        condition: Condition::HasLivingEnemy,
        max_count: Some(Expression::Constant { value: 0. }),
        effects: vec![hit(Target::AbilityTarget)],
    };
    let filtered = Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        condition: Condition::AfterFirstWave,
        effects: vec![],
        empty_effects: vec![skipped],
    };
    let mut edges = filtered.semantics().edges();
    let selected = edges.next().unwrap();
    assert!(matches!(
        selected.role,
        BranchRole::Filtered(Condition::AfterFirstWave)
    ));
    assert!(selected.effects.is_empty());
    let empty = edges.next().unwrap();
    assert!(matches!(empty.role, BranchRole::Empty));
    assert!(edges.next().is_none());
    let body = empty.effects[0].semantics().edges().next().unwrap();
    assert!(matches!(
        body.role,
        BranchRole::Repeat(RepeatRule::While(
            Condition::HasLivingEnemy,
            Some(Expression::Constant { value: 0. })
        ))
    ));
    assert_eq!(body.effects[0].kind(), EffectKind::FixedDamage);
    assert!(!filtered.can_follow_attack(&Mechanics::default()));
    assert!(!analyze(&filtered).enemy.requires_primary());
}

#[test]
fn resource_results_have_one_edge_and_only_target_selectors_declare_support() {
    use crate::model::{ResourceOperation, UnitId, UnitResource};
    let target = Target::ContextTarget;
    assert_eq!(energy(target).semantics().edges().count(), 0);
    for (resource, support, needs_primary) in [
        (
            Resource::Target {
                target,
                kind: UnitResource::Energy,
            },
            Some(target),
            true,
        ),
        (
            Resource::Unit {
                unit: UnitId(1),
                kind: UnitResource::Energy,
            },
            None,
            false,
        ),
        (
            Resource::SkillPoints {
                side: TargetSide::Friendly,
            },
            None,
            true,
        ),
        (Resource::Punchlines, None, true),
    ] {
        for on_result in [vec![], vec![hit(Target::AbilityTarget)]] {
            let attacks = !on_result.is_empty();
            let effect = Effect::ChangeResource {
                resource: resource.clone(),
                operation: ResourceOperation::Add,
                amount: Expression::Constant { value: 1. },
                on_result,
            };
            let node = effect.semantics();
            assert_eq!(node.support_target(), support);
            let mut edges = node.edges();
            let result = edges.next().unwrap();
            assert!(matches!(result.role, BranchRole::ResourceResult));
            assert_eq!(result.effects.len(), usize::from(attacks));
            assert!(edges.next().is_none());
            assert_eq!(effect.can_follow_attack(&Mechanics::default()), !attacks);
            assert_eq!(
                analyze(&effect).enemy.requires_primary(),
                attacks && needs_primary
            );
            let prepare = Effect::PrepareSkill {
                max_uses_per_turn: 1,
                count_free_sp: false,
            };
            let prepared = ActionTargets::analyze(&[prepare, effect.clone()]);
            assert_eq!(prepared.enemy.requires_primary(), attacks);
        }
    }
}

#[test]
fn runtime_callbacks_are_not_inline_children_of_their_call_site() {
    let attach = Effect::AddAbility {
        id: "relay".into(),
        target: Target::SelfUnit,
        variables: vec![],
    };
    let invoke = Effect::WithAttachedAbility {
        id: "relay".into(),
        effects: vec![Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        }],
    };
    assert_eq!(attach.semantics().edges().count(), 0);
    assert!(!attach.can_follow_attack(&Mechanics::default()));
    assert!(!Effect::RemoveAbility {
        id: "relay".into(),
        target: Target::SelfUnit,
    }
    .can_follow_attack(&Mechanics::default()));
    assert!(!analyze(&attach).may_reselect());
    let call = invoke.semantics().edges().next().unwrap();
    assert!(matches!(call.role, BranchRole::Optional));
    assert_eq!(call.effects[0].kind(), EffectKind::SelectNextEnemy);
    assert!(analyze(&invoke).may_reselect());
}
