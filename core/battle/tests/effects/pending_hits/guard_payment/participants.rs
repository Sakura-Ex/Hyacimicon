//! 付款期间更换出手者或面板。已扣的费用和份额保留，剩余伤害仍受原绑定约束。
use super::*;

fn by_panel() -> Effect {
    Effect::ElementalDamageBy {
        panel: Target::ContextTarget,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 100. },
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

fn by_attacker(attacker: Target, panel: Target) -> Effect {
    Effect::AdditionalDamageBy {
        attacker,
        panel,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 100. },
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        counts_as_hit: true,
        target: Target::AllEnemies,
    }
}

fn extra_break(attacker: Target, panel: Target) -> Effect {
    Effect::AdditionalBreakDamageBy {
        attacker,
        panel,
        ratio: Expression::Constant { value: 1. },
        element: Element::Ice,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    }
}

/// 敌人向同侧的另一名单位借用角色。付款反击只有该角色会归零，执行者始终在场。
fn borrowed(hit: Effect, hp: f64, guard: Option<f64>, revive: bool) -> Scenario {
    let mut hero = unit(HERO, 1.);
    hero.initial_hp = hp;
    let mut party = vec![hero];
    if let Some(health) = guard {
        let mut ally = unit(OWNER, 1.);
        ally.initial_hp = health;
        party.push(ally);
    }
    let lender = UnitId(party.len() + 1);
    let mut s = guarded(
        party,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![hit],
        }],
        vec![Effect::TrueDamage {
            amount: Expression::Constant { value: 100. },
            target: Target::AllEnemies,
        }],
    );
    let mut partner = unit(lender, 1.);
    partner.initial_hp = 100.;
    partner.revival = revive.then(revival);
    s.waves[0].push(partner);
    for u in s.allies.iter().chain(&s.waves[0]) {
        s.mechanics
            .battle_profiles
            .insert(u.id, BattleProfile::new(1, None, Element::Ice));
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: [(Element::Ice, 0.)].into(),
                resistance: [(Element::Ice, 0.)].into(),
            },
        );
    }
    s.mechanics.toughness.insert(HERO, 20.);
    s.mechanics.max_toughness.insert(HERO, 20.);
    if guard.is_some() {
        let share = timed_status(
            &mut s,
            "share",
            StatusKind::Buff,
            3,
            &[],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.mechanics
            .damage_shares
            .insert("cw/status/share".into(), 0.5);
        s.mechanics
            .register_trigger(Trigger::new(OWNER, BattleEvent::BattleStart, vec![share]));
    }
    s
}

#[test]
fn a_replacement_cannot_finish_the_old_hit_even_when_its_id_and_panel_match() {
    for revive in [false, true] {
        for hit in [
            by_panel(),
            Effect::DerivedDamage {
                source: Target::ContextTarget,
                amount: Expression::Constant { value: 100. },
                final_formula: FinalFormulaType::ByBaseDamage,
                target: Target::AllEnemies,
            },
            by_attacker(Target::SelfUnit, Target::ContextTarget),
            by_attacker(Target::ContextTarget, Target::SelfUnit),
            extra_break(Target::SelfUnit, Target::ContextTarget),
            extra_break(Target::ContextTarget, Target::SelfUnit),
        ] {
            let s = borrowed(hit, 10., None, revive);
            let r = simulate(&s, 5).unwrap();
            assert_payment(&r);
            close(state(&r, ENEMY).hp, if revive { 500. } else { 0. });
            close(state(&r, OWNER).hp, 900.);
            close(state(&r, HERO).hp, 10.);
            close(state(&r, OWNER).energy, 0.);
        }
    }
}

#[test]
fn shares_and_later_targets_use_the_binding_from_before_payment() {
    for (target_hp, guard_hp, spent) in [(10., 1000., 50.), (1000., 10., 0.)] {
        for hit in [
            by_panel(),
            by_attacker(Target::SelfUnit, Target::ContextTarget),
        ] {
            let s = borrowed(hit, target_hp, Some(guard_hp), true);
            let r = simulate(&s, 9).unwrap();
            assert_payment(&r);
            close(state(&r, UnitId(3)).hp, 500.);
            close(state(&r, HERO).hp, target_hp);
            close(state(&r, OWNER).hp, guard_hp - spent);
            close(state(&r, ENEMY).energy, if spent > 0. { 10. } else { 0. });
        }
    }
}

#[test]
fn naming_the_caster_for_both_roles_still_requires_its_original_life() {
    for hit in [
        by_attacker(Target::SelfUnit, Target::SelfUnit),
        extra_break(Target::SelfUnit, Target::SelfUnit),
    ] {
        let mut s = borrowed(hit, 10., None, false);
        s.waves[0][0].initial_hp = 100.;
        s.waves[0][0].revival = Some(revival());
        let r = simulate(&s, 3).unwrap();
        assert_payment(&r);
        close(state(&r, OWNER).hp, 500.);
        close(state(&r, HERO).hp, 10.);
        close(state(&r, OWNER).energy, 0.);
    }
}
