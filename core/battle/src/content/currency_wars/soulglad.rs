//! 4.7 S2 dfdfe3337，GridFightFrontSkill 1513029901..=1513029903。
//! 费用和星级档位取自 GridFightRoleBasicInfo、GridFightRoleStar。
use crate::content::prelude::{BattleRow, CharacterBuild};
use currency_wars_rules::PHAINON_ROLE;
use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};

const AVENTURINE_SP: u32 = 151302;

struct Growth {
    // 有效生命、速度的独立倍率，按星级从一星开始。
    factors: &'static [(f64, f64)],
    front: &'static [f64],
    back: &'static [f64],
}

fn lower_cost(role: u32) -> Option<Growth> {
    const ONE: &[(f64, f64)] = &[(1., 1.), (1.3, 1.1), (1.6, 1.2), (1.9, 1.3)];
    const TWO: &[(f64, f64)] = &[(1.15, 1.1), (1.495, 1.21), (1.84, 1.32), (2.185, 1.43)];
    const TWO_ALT: &[(f64, f64)] = &[(1.1, 1.1), (1.32, 1.21), (1.54, 1.32), (1.76, 1.44)];
    const THREE: &[(f64, f64)] = &[(1.3, 1.2), (1.69, 1.32), (2.08, 1.44)];
    const THREE_ALT: &[(f64, f64)] = &[(1.2, 1.2), (1.44, 1.32), (1.68, 1.43)];
    const P100: &[f64] = &[100., 160., 220., 280.];
    const P125: &[f64] = &[125., 200., 275., 350.];
    const P150: &[f64] = &[150., 240., 330.];
    const ALT100: &[f64] = &[100., 140., 180., 220.];
    const ALT125: &[f64] = &[125., 175., 225., 275.];
    const ALT150: &[f64] = &[150., 210., 270.];
    const ONE_ALT: &[(f64, f64)] = &[(1., 1.), (1.2, 1.1), (1.4, 1.2), (1.6, 1.3)];
    const SPECIAL_BACK: &[f64] = &[100., 180., 280., 400.];
    const NONE: &[f64] = &[];
    let (factors, front, back) = match role {
        100402 | 120402 | 121002 | 122202 | 122402 | 122502 | 130702 | 141202 | 150102 | 150302 => {
            (ONE, P100, P100)
        }
        111202 => (ONE, P100, SPECIAL_BACK),
        131502 | 140502 => (ONE, P100, NONE),
        141302 => (ONE_ALT, ALT100, ALT100),
        110502 | 121102 => (TWO_ALT, ALT100, ALT125),
        130602 => (TWO_ALT, ALT125, NONE),
        140402 | 151202 => (TWO_ALT, ALT125, ALT125),
        122102 | 131302 | 141002 | 150502 => (TWO, P125, P125),
        130902 | 131002 | 140102 => (TWO, P125, NONE),
        120302 | 132102 | 800902 => (THREE, P150, P150),
        121802 | 122002 | 150602 => (THREE, P150, NONE),
        131702 | 140602 | 150202 => (THREE, P100, P150),
        120802 => (THREE_ALT, ALT100, ALT150),
        121202 | 140702 => (THREE_ALT, ALT150, ALT150),
        _ => return None,
    };
    Some(Growth {
        factors,
        front,
        back,
    })
}

pub(crate) fn max_stars(role: u32) -> u8 {
    lower_cost(role).map_or(3, |growth| growth.factors.len() as u8)
}

pub(crate) struct Promotion {
    pub index: usize,
    pub hp_factor: f64,
    pub speed_factor: f64,
    pub front_base: f64,
    pub back_base: Option<f64>,
}

pub(crate) fn promotion(
    lineup: &[CharacterBuild],
    seed: u64,
    line_row: impl Fn(usize) -> Option<BattleRow>,
) -> Option<Promotion> {
    let front = |id| {
        lineup
            .iter()
            .enumerate()
            .any(|(i, b)| b.id == id && line_row(i) == Some(BattleRow::Front))
    };
    // 白厄入场会把其他前台转为薪火，砂金此时没有入场天赋。
    if !front(AVENTURINE_SP) || front(PHAINON_ROLE) {
        return None;
    }
    let mut candidates: Vec<_> = lineup
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            line_row(i)?;
            let growth = lower_cost(b.id)?;
            (b.stars > 0 && usize::from(b.stars) < growth.factors.len()).then_some((i, growth))
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(1513029901);
    // 拒绝不足一整组的尾部，避免取模偏差。
    let n = candidates.len() as u64;
    let end = u64::MAX - u64::MAX % n;
    let chosen = loop {
        let roll = rng.next_u64();
        if roll < end {
            break (roll % n) as usize;
        }
    };
    let (i, growth) = candidates.swap_remove(chosen);
    let next = usize::from(lineup[i].stars);
    let (hp, speed) = growth.factors[next - 1];
    let (new_hp, new_speed) = growth.factors[next];
    Some(Promotion {
        index: i,
        hp_factor: new_hp / hp,
        speed_factor: new_speed / speed,
        front_base: growth.front[next],
        back_base: growth.back.get(next).copied(),
    })
}
