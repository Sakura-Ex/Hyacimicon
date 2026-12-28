use super::*;
use crate::content::characters::attack_hit;

/// 两种形态共用的无消耗动作，普通战技和普攻分别覆盖战技点消耗和恢复。
pub(super) fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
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
    attack_hit(
        Element::Physical,
        target,
        attack_type,
        ratio,
        amount,
        b.break_damage,
    )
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
            ..action(SKILL, ActionKind::Skill, strike)
        },
        Action {
            sp_gain: 1,
            ..action(NORMAL, ActionKind::Basic, normal)
        },
        action(ULTIMATE, ActionKind::Ultimate, vec![]),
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
