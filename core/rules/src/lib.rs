//! 运营与战斗共用的货币战争规则和输入类型。

mod account;
pub use account::RunAccount;
pub mod investment;

/// 4.8 GridFightSPSilverWolfChoose 按解锁星级分组。
pub fn silver_wolf_console_star(id: u32) -> Option<u8> {
    match id {
        353301..=353304 => Some(1),
        353401..=353408 => Some(2),
        353501..=353508 | 353601 => Some(3),
        _ => None,
    }
}

/// 单名角色造成、承受的最终伤害百分比。100 表示原伤害。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct DamagePercent {
    pub dealt: u16,
    pub taken: u16,
}

impl Default for DamagePercent {
    fn default() -> Self {
        Self {
            dealt: 100,
            taken: 100,
        }
    }
}

/// 运营已确定生效的百相共吟羁绊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImbibitorLunaePath {
    Summon,
    Combo,
    Healing,
    Counter,
}

/// 运营目录中的羁绊进度。人数和生效门槛均由备战局面提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub struct LineupTrait {
    /// 赛季羁绊编号。旧回放和未识别的目录条目可缺省。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub id: Option<u32>,
    pub members: usize,
    pub active_threshold: usize,
}

/// 4.8 GridFightClaraEnhance 的已选条目。运营端传入实际选择，保留重复战备升级。
#[derive(Clone, Debug, Default)]
pub struct SvarogBuild {
    pub enhancements: Vec<u32>,
}

impl SvarogBuild {
    pub fn has(&self, id: u32) -> bool {
        self.enhancements.contains(&id)
    }

    /// 检查编号与重复选择。独立战斗场景可直接指定高阶效果。
    /// 正式对局由运营在逐次选择时另行检查前置等级、次数和费用。
    pub fn validate(&self) -> Result<(), String> {
        let mut selected = std::collections::BTreeSet::new();
        for &id in &self.enhancements {
            match id {
                4001 => continue,
                1001..=1006 | 2001..=2006 | 3001..=3009 | 5001 => (),
                _ => return Err(format!("unknown Svarog enhancement {id}")),
            }
            if !selected.insert(id) {
                return Err(format!("duplicate Svarog enhancement {id}"));
            }
        }
        Ok(())
    }
}

/// 白厄在货币战争中的角色编号。
pub const PHAINON_ROLE: u32 = 140802;

/// 4.8 GridFightRoleBasicInfo、GridFightTraitConstValueS2 的黄金裔名单和
/// GridFightPhanionUniqueTrait。特殊表已含加成，直接查表保留高星特例。
pub fn phainon_flame_value(role: u32, stars: u8) -> Option<u32> {
    let values: &[u32] =
        match role {
            140502 | 141202 | 141302 => &[3, 7, 18, 47],
            100402 | 111202 | 120402 | 121002 | 122202 | 122402 | 122502 | 130702 | 131502
            | 150102 | 150302 => &[2, 6, 14, 36],
            140402 | 141002 => &[4, 10, 28, 73],
            110502 | 121102 | 122102 | 130602 | 130902 | 131002 | 131302 | 140102 | 150502
            | 151202 => &[3, 8, 21, 56],
            140602 | 140702 => &[5, 14, 45],
            120302 | 120802 | 121202 | 121802 | 122002 | 131702 | 132102 | 150202 | 150602
            | 800902 => &[4, 11, 35],
            140302 | 140902 | 141502 => &[7, 17, 260],
            110302 | 120502 | 121702 | 130402 | 130802 | 150702 | 151002 | 151302 | 121502
            | 151112 => &[5, 13, 200],
            140202 | PHAINON_ROLE | 141402 => &[8, 26, 3355, 6330],
            100502 | 110702 | 121402 | 150402 | 131402 | 121302 | 604202 | 151122 | 151132 => {
                &[6, 20, 1000, 5000]
            }
            _ => return None,
        };
    values.get(usize::from(stars.checked_sub(1)?)).copied()
}

/// 只有帕姆王与丹恒·腾荒必须留在后台。其他角色错位时按实际站位决定技能。
pub fn requires_back_row(role: u32) -> bool {
    matches!(role, 604202 | 141402)
}
