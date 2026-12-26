//! 伤害、治疗与护盾的确定性数值计算。
//!
//! 调用方按本次命中组装 [`DamageInput`]，传入已经判定的暴击结果调用 [`damage`]。
//! 治疗和护盾分别调用 [`heal`] 和 [`shield`]。返回值保留浮点精度，生命、护盾和
//! 上限由战斗引擎处理。计算失败时可修正参数后重新调用。

#[derive(Debug, Clone)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 一次直接命中的乘区参数。比例用小数表示，无加成时填零，独立倍率填一。
/// 调用方负责提供有限且符合场景范围的面板值。
pub struct DamageInput {
    /// 已经合成的单次基础伤害。
    pub base_damage: f64,
    /// 攻击方等级。
    pub attacker_level: u16,
    /// 目标在应用本击减防和无视防御前的防御力。
    pub defense: f64,
    /// 本击合计减防比例，含目标提供的减防。
    pub defense_reduction: f64,
    /// 攻击方无视防御的比例。
    pub defense_ignore: f64,
    /// 目标抗性或按元素关联的完整抗性。
    pub resistance: f64,
    /// 攻击方的抗性穿透。
    pub resistance_penetration: f64,
    /// 本击合计增伤，0.2 表示提高 20%，下限为 -1。
    pub damage_bonus: f64,
    /// 本击合计易伤，含攻击方针对本击提供的易伤。
    pub vulnerability: f64,
    /// 已击破时韧性倍率为 1，未击破时为 0.9。
    pub toughness_broken: bool,
    /// 合计减伤比例，0.25 表示保留 75% 伤害，最大为 1。
    pub damage_reduction: f64,
    /// 已合成的独立倍率，1 保持伤害，0 使伤害归零。
    pub independent_multiplier: f64,
    /// 暴击伤害加成，暴击倍率为一加此值。
    pub crit_damage: f64,
}

/// 返回有限计算结果，遇到 NaN 或无穷值时附带字段名报错。
fn finite(name: &str, value: f64) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{name} must be finite"))
    }
}

/// 减伤超过 100% 会产生负伤害，在应用其他独立减伤前拒绝。
pub(crate) fn damage_retention(reduction: f64) -> Result<f64, String> {
    if !reduction.is_finite() || reduction > 1.0 {
        return Err("assembled damage reduction must be finite and at most 1".into());
    }
    Ok(1.0 - reduction)
}

/// 按约定顺序应用已组装的直接伤害乘区，返回有限的伤害量。
///
/// 从基础伤害开始，依次乘以增伤、独立、防御、抗性、韧性、易伤、暴击和减伤保留倍率。
/// 令 `L = 10 × 攻击方等级 + 200`，防御倍率为
/// `L / (L + 防御力 × max(0, 1 - (减防 + 无视防御)))`。
/// 抗性扣除穿透后限制在 `[-1, 0.9]`，用一减去该值求抗性倍率。
/// 仅当 `critical` 为真时乘以 `1 + crit_damage`。
///
/// # 错误
///
/// 减伤非有限或超过 1、合计增伤低于 -1、暴伤为负（即使未暴击）时返回错误。
/// 计算中检查的中间值或逐次乘积非有限时也返回错误。
///
/// # 示例
///
/// 80 级攻击者的等级项为 1000，面对 1000 防御时伤害减半。减防和无视防御
/// 合计超过 100% 后，防御倍率保持为一。
///
/// ```
/// use battle_core::math::{damage, DamageInput};
///
/// let mut hit = DamageInput {
///     base_damage: 100.0, attacker_level: 80, defense: 1000.0,
///     defense_reduction: 0.0, defense_ignore: 0.0,
///     resistance: 0.0, resistance_penetration: 0.0,
///     damage_bonus: 0.0, vulnerability: 0.0, toughness_broken: true,
///     damage_reduction: 0.0, independent_multiplier: 1.0, crit_damage: 0.5,
/// };
/// assert_eq!(damage(&hit, false).unwrap(), 50.0);
/// hit.defense_reduction = 0.75;
/// hit.defense_ignore = 0.5;
/// assert_eq!(damage(&hit, true).unwrap(), 150.0);
/// hit.damage_reduction = 1.0;
/// assert_eq!(damage(&hit, true).unwrap(), 0.0);
/// hit.damage_reduction = 1.01;
/// assert!(damage(&hit, false).is_err());
/// ```
pub fn damage(input: &DamageInput, critical: bool) -> Result<f64, String> {
    damage_with_retention(input, critical, damage_retention(input.damage_reduction)?)
}

/// 直接乘以已合成的保留倍率，避免换算成减伤比例再还原时损失精度。
pub(crate) fn damage_with_retention(
    input: &DamageInput,
    critical: bool,
    damage_reduction_multiplier: f64,
) -> Result<f64, String> {
    // 这两项可由运行中的 Modifier 与元素增伤合成，静态配置无法保证合计下界。
    if input.damage_bonus < -1.0 {
        return Err("combined damage bonus must be >= -1".into());
    }
    if input.crit_damage < 0.0 {
        return Err("combined critical damage must be >= 0".into());
    }
    let level_term = f64::from(input.attacker_level) * 10.0 + 200.0;
    let defense_penetration = finite(
        "combined defense penetration",
        input.defense_reduction + input.defense_ignore,
    )?;
    let defense_remaining = (1.0 - defense_penetration).max(0.0);
    let defense_multiplier = level_term
        / finite(
            "defense denominator",
            input.defense * defense_remaining + level_term,
        )?;
    let effective_resistance = finite(
        "effective resistance",
        input.resistance - input.resistance_penetration,
    )?;
    let resistance_multiplier = 1.0 - effective_resistance.clamp(-1.0, 0.9);
    let damage_bonus_multiplier = finite("damage bonus multiplier", 1.0 + input.damage_bonus)?;
    let vulnerability_multiplier = finite("vulnerability multiplier", 1.0 + input.vulnerability)?;
    let toughness_multiplier = if input.toughness_broken { 1.0 } else { 0.9 };
    let critical_multiplier = if critical {
        finite("critical multiplier", 1.0 + input.crit_damage)?
    } else {
        1.0
    };
    // 当前接口中的最终伤害与虚弱乘区取 1。
    let mut amount = input.base_damage;
    for factor in [
        damage_bonus_multiplier,
        input.independent_multiplier,
        defense_multiplier,
        resistance_multiplier,
        toughness_multiplier,
        vulnerability_multiplier,
        1.0,
        critical_multiplier,
        1.0,
        damage_reduction_multiplier,
    ] {
        amount = finite("damage product", amount * factor)?;
    }
    Ok(amount)
}

/// 对已组装的治疗基础值应用治疗加成与受治疗加成。
///
/// 返回 `base_amount × (1 + outgoing_boost + incoming_boost)`。
/// 乘数为零时治疗量为零，乘数为负、乘数或结果非有限时返回错误。
///
/// ```
/// use battle_core::math::heal;
///
/// assert_eq!(heal(80.0, 0.25, 0.5).unwrap(), 140.0);
/// assert_eq!(heal(80.0, 0.0, -1.0).unwrap(), 0.0);
/// assert!(heal(80.0, 0.0, -1.25).is_err());
/// ```
pub fn heal(base_amount: f64, outgoing_boost: f64, incoming_boost: f64) -> Result<f64, String> {
    let multiplier = finite("healing multiplier", 1.0 + outgoing_boost + incoming_boost)?;
    if multiplier < 0.0 {
        return Err("negative healing multiplier".into());
    }
    finite("healing amount", base_amount * multiplier)
}

/// 返回 `base_amount × (1 + outgoing_boost)`。
/// 乘数或结果非有限时返回错误。有限的负值按原值返回，调用方负责约束加成范围。
///
/// ```
/// use battle_core::math::shield;
///
/// assert_eq!(shield(80.0, 0.25).unwrap(), 100.0);
/// assert_eq!(shield(80.0, -1.25).unwrap(), -20.0);
/// assert!(shield(f64::MAX, 1.0).is_err());
/// ```
pub fn shield(base_amount: f64, outgoing_boost: f64) -> Result<f64, String> {
    let multiplier = finite("shield multiplier", 1.0 + outgoing_boost)?;
    finite("shield amount", base_amount * multiplier)
}
