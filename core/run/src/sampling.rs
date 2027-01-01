use rand_chacha::rand_core::RngCore;

/// 拒绝不能均分的区间。单个候选不消耗随机数。
pub(crate) fn below(rng: &mut impl RngCore, upper: usize) -> usize {
    assert!(upper > 0, "随机上界必须为正");
    if upper == 1 {
        return 0;
    }
    let bound = upper as u64;
    let threshold = bound.wrapping_neg() % bound;
    loop {
        let value = rng.next_u64();
        if value >= threshold {
            return (value % bound) as usize;
        }
    }
}

/// 从 0..count 等概率无放回抽取 N 个下标。
pub(crate) fn distinct_indices<const N: usize>(
    count: usize,
    below: impl FnMut(usize) -> usize,
) -> [usize; N] {
    distinct_prefix(count, N, below)
}

/// 只抽取并填写前 take 个下标，剩余容量不消耗随机数。
pub(crate) fn distinct_prefix<const N: usize>(
    count: usize,
    take: usize,
    below: impl FnMut(usize) -> usize,
) -> [usize; N] {
    try_distinct_prefix(count, take, below)
        .expect("预先校验过候选数量，局内随机源返回半开区间内的下标")
}

/// 交易在发放前检查外部抽取结果。失败时，调用方仍持有原商品和所有角色。
pub(crate) fn try_distinct_prefix<const N: usize>(
    count: usize,
    take: usize,
    mut below: impl FnMut(usize) -> usize,
) -> Result<[usize; N], crate::choice::PoolError> {
    use crate::choice::PoolError;
    if count.min(N) < take {
        return Err(PoolError::Insufficient {
            required: take,
            available: count.min(N),
        });
    }
    let mut offers = [0; N];
    let mut used = [0; N];
    for (i, offer) in offers[..take].iter_mut().enumerate() {
        let remaining = count - i;
        let mut index = if remaining == 1 { 0 } else { below(remaining) };
        if index >= remaining {
            return Err(PoolError::InvalidRoll {
                upper: remaining,
                actual: index,
            });
        }
        // 将剩余候选中的下标映射回原表，跳过之前抽中的位置。
        for &skip in &used[..i] {
            if index < skip {
                break;
            }
            index += 1;
        }
        *offer = index;
        used[i] = index;
        used[..=i].sort_unstable();
    }
    Ok(offers)
}

pub(crate) fn weighted_index<T: Copy + Into<usize>>(weights: &[T], roll: usize) -> usize {
    weighted_position(weights.iter().copied().map(Into::into), roll)
}

/// 按输入顺序定位命中的半开区间。调用方已检查 roll 小于总权重。
pub(crate) fn weighted_position(weights: impl Iterator<Item = usize>, mut roll: usize) -> usize {
    for (i, weight) in weights.enumerate() {
        if roll < weight {
            return i;
        }
        roll -= weight;
    }
    unreachable!("draw must be below the weight total")
}

/// 等概率选择一个候选，空集合和单个候选都保留随机源。
pub(crate) fn pick<T>(
    mut choices: impl Iterator<Item = T> + Clone,
    below: &mut (impl FnMut(usize) -> usize + ?Sized),
) -> Option<T> {
    match choices.clone().count() {
        0 => None,
        1 => choices.next(),
        n => choices.nth(below(n)),
    }
}
