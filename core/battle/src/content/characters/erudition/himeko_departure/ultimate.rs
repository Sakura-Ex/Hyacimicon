//! 终结技开始时结算一次费用。每次选择决定下一段光束或脉冲，期间保留当前充能。
use super::{add, check, growth, hit, n, BEAMS, SOURCE, USED};
use crate::{content::prelude::*, expression::Expression as Expr};

pub(super) const ULTIMATE: ActionKey = ActionKey::new("himeko_departure.ultimate");
const BEAM: ActionKey = ActionKey::new("himeko_departure.beam");
const PULSE: ActionKey = ActionKey::new("himeko_departure.pulse");
pub(super) const REMAINING: VariableKey = VariableKey::new(8, "himeko_departure.remaining");

pub(super) const SPENT: VariableKey = VariableKey::new(9, "himeko_departure.spent");

fn gain(amount: f64, cap: u8) -> Effect {
    SOURCE.set(Expr::Minimum {
        left: add(SOURCE, n(amount)).into(),
        right: n(f64::from(cap)).into(),
    })
}

fn threshold(points: f64, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: check(SPENT, Comparison::GreaterEqual, points),
        then_effects,
        else_effects,
    }
}

fn action(id: ActionKey, effects: Vec<Effect>) -> Action {
    // 子招只由分段操作选取，实际命中始终归属外层终结技。
    Action {
        id: id.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 登记终结技与分段选项，脉冲按施放前的充能快照结算。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
) -> Result<(), String> {
    let level = build.levels.ultimate + 2 * u8::from(build.eidolons >= 3);
    if !(1..=15).contains(&level) {
        return Err(format!("invalid Himeko Departure ultimate level {level}"));
    }
    let scale = 1. + 0.1 * growth(level);
    let e6 = build.eidolons >= 6;
    let cap = if e6 { 6 } else { 3 };
    let damage = |target, ratio: f64, stance| {
        let ratio = if build.eidolons >= 2 {
            ratio * 1.3
        } else {
            ratio
        };
        hit(build, target, AttackType::Ultimate, ratio, stance)
    };
    let bounce = |hits, ratio, stance| Effect::DynamicBounce {
        hits,
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: damage(Target::ContextTarget, ratio, stance),
    };

    let mut opening = vec![REMAINING.set(add(BEAMS, n(6.)))];
    if build.traces.b3 {
        opening.push(gain(3., cap));
    }
    let mut beam = damage(Target::AllEnemies, 0.16 * scale, 6.);
    beam.push(gain(if e6 { 2. } else { 1. }, cap));
    beam.push(REMAINING.set(add(REMAINING, n(-1.))));

    // 先保存实际消耗量。弹射与六魂追加群伤读取同一份快照。
    let base = 0.15 * scale;
    let ordinary = vec![bounce(SPENT.read(), base, 6.)];
    let bounces = if build.traces.b3 {
        vec![threshold(
            3.,
            vec![bounce(SPENT.read(), base + 0.3, 6.)],
            ordinary,
        )]
    } else {
        ordinary
    };
    let mut pulse = vec![
        SPENT.set(SOURCE.read()),
        SOURCE.set(n(0.)),
        threshold(2., bounces, vec![]),
    ];
    if e6 {
        pulse.push(threshold(6., damage(Target::AllEnemies, 1.6, 0.), vec![]));
    }
    pulse.push(SPENT.set(n(0.)));
    pulse.extend(damage(Target::AllEnemies, 0.1 * scale, 6.));

    let mut last = vec![bounce(n(3.), 0.4 * scale, 12.)];
    last.push(REMAINING.set(n(0.)));
    last.push(USED.set(n(0.)));
    scene.add_action(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 150.,
        energy_gain: 5.,
        ..action(ULTIMATE, opening)
    });
    scene.add_action(action(BEAM, beam));
    scene.add_action(action(PULSE, pulse));
    scene.set_charge_sequence(ChargeSequence {
        ultimate: ULTIMATE.into(),
        charge: BEAM.into(),
        release: PULSE.into(),
        remaining: REMAINING.id(),
        resource: SOURCE.id(),
        release_at: cap,
        finish: last,
    });
    Ok(())
}
