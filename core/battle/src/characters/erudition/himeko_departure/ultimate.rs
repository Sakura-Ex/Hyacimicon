//! 4.7 151003、151008、151009、151014。整轮操控沿用一次终结技的费用和事件。
use super::{add, check, finish, growth, hit, n, read, set, BEAMS, SOURCE};
use crate::{expression::Expression as Expr, model::*};

pub(super) const ULTIMATE: &str = "himeko_departure.ultimate";
const BEAM: &str = "himeko_departure.beam";
const PULSE: &str = "himeko_departure.pulse";
const REMAINING: &str = "himeko_departure.remaining";

const SPENT: &str = "himeko_departure.spent";

fn gain(amount: f64, cap: u8) -> Effect {
    set(
        SOURCE,
        Expr::Minimum {
            left: add(SOURCE, n(amount)).into(),
            right: n(f64::from(cap)).into(),
        },
    )
}

fn threshold(points: f64, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: check(SPENT, Comparison::GreaterEqual, points),
        then_effects,
        else_effects,
    }
}

fn action(id: &str, effects: Vec<Effect>) -> Action {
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

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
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

    let mut opening = vec![set(REMAINING, add(BEAMS, n(6.)))];
    if build.traces.b3 {
        opening.push(gain(3., cap));
    }
    let mut beam = damage(Target::AllEnemies, 0.16 * scale, 6.);
    beam.push(gain(if e6 { 2. } else { 1. }, cap));
    beam.push(set(REMAINING, add(REMAINING, n(-1.))));

    // 先保存实际消耗量。弹射与六魂追加群伤读取同一份快照。
    let base = 0.15 * scale;
    let ordinary = vec![bounce(read(SPENT), base, 6.)];
    let bounces = if build.traces.b3 {
        vec![threshold(
            3.,
            vec![bounce(read(SPENT), base + 0.3, 6.)],
            ordinary,
        )]
    } else {
        ordinary
    };
    let mut pulse = vec![
        set(SPENT, read(SOURCE)),
        set(SOURCE, n(0.)),
        threshold(2., bounces, vec![]),
    ];
    if e6 {
        pulse.push(threshold(6., damage(Target::AllEnemies, 1.6, 0.), vec![]));
    }
    pulse.push(set(SPENT, n(0.)));
    pulse.extend(damage(Target::AllEnemies, 0.1 * scale, 6.));

    let mut last = vec![bounce(n(3.), 0.4 * scale, 12.)];
    last.push(set(REMAINING, n(0.)));
    last.extend(finish(build));
    let actions = &mut scene.allies[index].actions;
    actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 150.,
        energy_gain: 5.,
        ..action(ULTIMATE, opening)
    });
    actions.push(action(BEAM, beam));
    actions.push(action(PULSE, pulse));
    scene.mechanics.charge_sequences.insert(
        build.owner.clone(),
        ChargeSequence {
            ultimate: ULTIMATE.into(),
            charge: BEAM.into(),
            release: PULSE.into(),
            remaining: REMAINING.into(),
            resource: SOURCE.into(),
            release_at: cap,
            finish: last,
        },
    );
    Ok(())
}
