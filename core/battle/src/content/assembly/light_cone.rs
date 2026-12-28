//! 把配置表编号和叠影等级填入 [`LightConeBuild`]，交给 [`crate::content::UnitDefinition`]。
//! 装配时由 [`crate::content::UnitCatalog`] 按编号查找规则，再根据实际站位和命途决定是否安装被动。

use std::num::NonZeroU16;

/// 对应 4.8.0 `EquipmentConfig.EquipmentID` 的非零光锥编号。
///
/// 编号可用于查表和推断星级。是否有安装规则由本场目录决定。
///
/// ```
/// use battle_core::content::LightConeId;
///
/// assert_eq!(LightConeId::new(0), None);
/// let id = LightConeId::A_GROUNDED_ASCENT;
/// assert_eq!(id.raw(), 23034);
/// assert_eq!((id.series(), id.rarity()), (23, Some(5)));
/// assert_eq!(LightConeId::new(1).unwrap().rarity(), None);
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct LightConeId(NonZeroU16);

impl LightConeId {
    /// 回到大地的飞行。
    pub const A_GROUNDED_ASCENT: Self = Self::new(23034).unwrap();
    /// 如果时间是一朵花。
    pub const IF_TIME_WERE_A_FLOWER: Self = Self::new(23038).unwrap();
    /// 血火啊，燃烧前路。
    pub const FLAME_OF_BLOOD_BLAZE_MY_PATH: Self = Self::new(23039).unwrap();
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
///
/// 光锥和遗器使用独立的编号类型。即使原始数值相同，也要按配置表选择对应类型。
///
/// ```
/// use battle_core::content::{LightConeBuild, LightConeId, RelicSetId};
///
/// let cone_id = LightConeId::new(1).unwrap();
/// let set_id = RelicSetId::new(1).unwrap();
/// assert_eq!(cone_id.raw(), set_id.raw());
/// let id = cone_id;
/// let cone = LightConeBuild { id, superimposition: 1 };
/// assert_eq!(cone.id.raw(), 1);
/// ```
///
/// 把套装编号填入光锥字段会产生类型错误。
///
/// ```compile_fail
/// use battle_core::content::{LightConeBuild, LightConeId, RelicSetId};
///
/// let cone_id = LightConeId::new(1).unwrap();
/// let set_id = RelicSetId::new(1).unwrap();
/// assert_eq!(cone_id.raw(), set_id.raw());
/// let id = set_id;
/// let cone = LightConeBuild { id, superimposition: 1 };
/// assert_eq!(cone.id.raw(), 1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct LightConeBuild {
    /// 光锥编号。
    pub id: LightConeId,
    /// 叠影等级，对应 `EquipmentSkillConfig.Level` 和 `GridFightBackEquipment.Level`。
    /// 组装阵容时按 4.8.0 的 `EquipmentConfig.MaxRank` 校验，允许 1 至 5。
    pub superimposition: u8,
}
