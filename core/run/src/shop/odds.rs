//! 先应用轮换费用，再按花园加成重新分配五费概率。
use crate::generated_run_catalog::economy::COST_ODDS;
// 调高目标费用，其余费用按原比例重新分配，累计取整后作差确保总和为 100。
fn boost_cost(base: [u8; 5], target: usize, by: u8) -> [u8; 5] {
    let selected = base[target];
    if selected == 100 || by == 0 {
        return base;
    }
    let increased = selected.saturating_add(by).min(100);
    let mut seen = 0_u16;
    let mut assigned = 0_u16;
    std::array::from_fn(|tier| {
        if tier == target {
            return increased;
        }
        seen += u16::from(base[tier]);
        let share = seen * u16::from(100 - increased) / u16::from(100 - selected);
        let points = share - assigned;
        assigned = share;
        points as u8
    })
}

// 费用轮换先翻倍，再加花园提供的五费百分点。相同组合跨局共用，首次出现时计算。
type LevelOdds = [[u8; 5]; COST_ODDS.len()];
static MODIFIED_ODDS: [[std::sync::OnceLock<LevelOdds>; 101]; 6] =
    [const { [const { std::sync::OnceLock::new() }; 101] }; 6];

pub(super) fn for_level(level: u8, rotation: Option<u8>, five: u8) -> &'static [u8; 5] {
    let level = usize::from(level - 1);
    if rotation.is_none() && five == 0 {
        return &COST_ODDS[level];
    }
    let index = rotation.map_or(0, usize::from);
    &MODIFIED_ODDS[index][usize::from(five)].get_or_init(|| {
        COST_ODDS.map(|base| {
            let odds = if let Some(cost) = rotation {
                let target = usize::from(cost - 1);
                boost_cost(base, target, base[target])
            } else {
                base
            };
            boost_cost(odds, 4, five)
        })
    })[level]
}
