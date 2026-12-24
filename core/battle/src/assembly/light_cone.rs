//! 角色养成中的光锥编号与叠影等级。

use std::num::NonZeroU16;

/// 对应 4.8.0 `EquipmentConfig.EquipmentID` 的非零光锥编号。
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LightConeId(NonZeroU16);

impl LightConeId {
    /// 回到大地的飞行。
    pub const A_GROUNDED_ASCENT: Self = Self::new(23034).unwrap();
    /// 黎明恰如此燃烧。
    pub const THUS_BURNS_THE_DAWN: Self = Self::new(23044).unwrap();

    /// 接受任意非零编号，零返回 `None`。
    pub const fn new(raw: u16) -> Option<Self> {
        match NonZeroU16::new(raw) {
            Some(id) => Some(Self(id)),
            None => None,
        }
    }

    /// 返回配置表中的原始编号。
    pub const fn raw(self) -> u16 {
        self.0.get()
    }

    /// 返回编号除以 1000 的整数部分，例如 23034 属于 23 系列。
    pub const fn series(self) -> u16 {
        self.raw() / 1000
    }

    /// 按 4.8.0 `EquipmentConfig.Rarity` 的编号段推断星级。
    ///
    /// 20 系列为三星，21、22 系列为四星，23、24 系列为五星，其他系列返回 `None`。
    /// 已知系列内尚未收录的编号也会得到对应星级。
    pub const fn rarity(self) -> Option<u8> {
        match self.series() {
            20 => Some(3),
            21 | 22 => Some(4),
            23 | 24 => Some(5),
            _ => None,
        }
    }
}

/// 角色装备的光锥及其叠影等级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightConeBuild {
    /// 光锥编号。
    pub id: LightConeId,
    /// 叠影等级，对应 `EquipmentSkillConfig.Level` 和 `GridFightBackEquipment.Level`。
    /// 组装阵容时按 4.8.0 的 `EquipmentConfig.MaxRank` 校验，允许 1 至 5。
    pub superimposition: u8,
}
