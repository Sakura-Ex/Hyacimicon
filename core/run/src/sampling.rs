/// 从 0..count 等概率无放回抽取 N 个下标。
pub(crate) fn distinct_indices<const N: usize>(
    count: usize,
    mut below: impl FnMut(usize) -> usize,
) -> [usize; N] {
    debug_assert!(count >= N);
    let mut offers = [0; N];
    let mut used = [0; N];
    for (i, offer) in offers.iter_mut().enumerate() {
        let remaining = count - i;
        let mut index = if remaining == 1 { 0 } else { below(remaining) };
        debug_assert!(index < remaining);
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
    offers
}

pub(crate) fn weighted_index<T: Copy + Into<usize>>(weights: &[T], mut roll: usize) -> usize {
    for (i, &weight) in weights.iter().enumerate() {
        if roll < weight.into() {
            return i;
        }
        roll -= weight.into();
    }
    unreachable!("draw must be below the weight total")
}
