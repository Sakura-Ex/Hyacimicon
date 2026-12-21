use super::*;

pub(super) fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

pub(super) fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: Expr,
    amount: f64,
) -> Vec<Effect> {
    let mut out = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage {
        out.push(Effect::ElementalToughness {
            amount,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    out
}

pub(super) fn blast(
    b: &CharacterBuild,
    main: f64,
    side: f64,
    weight: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut out = hit(
        b,
        AbilityTarget,
        AttackType::Direct,
        n(main * weight),
        stance * weight,
    );
    out.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(
            b,
            ContextTarget,
            AttackType::Direct,
            n(side * weight),
            (stance - 10.) * weight,
        ),
    });
    out
}

pub(super) fn build(b: &CharacterBuild) -> Vec<Action> {
    let basic = 0.4 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3));
    let skill = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
    let mut normal = hit(b, AbilityTarget, AttackType::Direct, n(basic), 10.);
    normal.push(Effect::AttackFinish);
    let mut strike = vec![flame(2.)];
    strike.extend(blast(b, 1.5 * skill, 0.6 * skill, 1., 20.));
    strike.push(Effect::AttackFinish);
    let mut actions = vec![
        Action {
            sp_cost: 1,
            ..action("phainon.skill", ActionKind::Skill, strike)
        },
        Action {
            sp_gain: 1,
            ..action("phainon.basic", ActionKind::Basic, normal)
        },
        action("phainon.ultimate", ActionKind::Ultimate, vec![]),
    ];
    if b.technique {
        actions.push(technique(b));
    }
    actions
}

pub(super) fn technique(b: &CharacterBuild) -> Action {
    let mut opening = hit(b, Target::AllEnemies, AttackType::Maze, n(2.), 20.);
    opening.push(Effect::AttackFinish);
    action(TECHNIQUE, ActionKind::FollowUp, opening)
}
