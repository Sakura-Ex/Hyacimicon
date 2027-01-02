//! 连续资源的越界量。每个有限 f64 都是最小次正规数的整数倍。
//! 仅在可能越界时计算三项和，保留抵消后的低位，最后一次舍入到最近偶数。

/// 返回 max(before + delta - limit, 0)。下限缺口用三个取反的参数计算。
pub(super) fn excess(before: f64, delta: f64, limit: f64) -> f64 {
    // 舍入单调。只有与端点相等时，舍入才可能掩盖越界。
    let sum = before + delta;
    if sum < limit || limit == f64::INFINITY {
        return 0.;
    }
    if sum == limit {
        // FastTwoSum：绝对值较大的项先从和中扣除，剩余误差可精确表示。
        let (large, small) = if before.abs() >= delta.abs() {
            (before, delta)
        } else {
            (delta, before)
        };
        return (small - (sum - large)).max(0.);
    }

    // 此时精确差额为正。最大有限数占 2098 位，三项相加至多占 2100 位。
    // 每个 53 位有效数最多左移 63 位，i128 还可容纳符号、累加和进位。
    let mut words = [0_i128; 33];
    for value in [before, delta, -limit] {
        let bits = value.abs().to_bits();
        let exponent = (bits >> 52) as usize;
        let implicit = i128::from(exponent != 0) << 52;
        let significand = implicit | i128::from(bits & ((1 << 52) - 1));
        let shift = exponent.saturating_sub(1);
        let term = significand << (shift % 64);
        words[shift / 64] += if value.is_sign_negative() {
            -term
        } else {
            term
        };
    }
    for i in 0..words.len() - 1 {
        words[i + 1] += words[i] >> 64;
        words[i] &= i128::from(u64::MAX);
    }
    let Some(top) = words.iter().rposition(|&word| word != 0) else {
        return 0.;
    };
    let width = top * 64 + (128 - words[top].leading_zeros()) as usize;
    if width <= 53 {
        // 次正规数和第一个正规区间的位模式就是整数本身。
        return f64::from_bits(words[0] as u64);
    }
    if width > 2098 {
        return f64::INFINITY;
    }

    // 取最高 53 位和紧邻的舍入位。更低位只需区分零与非零。
    let discarded = width - 54;
    let index = discarded / 64;
    let offset = discarded % 64;
    let pair = (words[index + 1] << 64) | words[index];
    let head = (pair >> offset) as u64;
    let tail =
        words[index] & ((1 << offset) - 1) != 0 || words[..index].iter().any(|&word| word != 0);
    let increment = head & 1 != 0 && (tail || head & 2 != 0);
    // 隐含位贡献一个指数单位。舍入进位可自然进入下一指数或正无穷。
    f64::from_bits((((width - 53) as u64) << 52) + (head >> 1) + u64::from(increment))
}
