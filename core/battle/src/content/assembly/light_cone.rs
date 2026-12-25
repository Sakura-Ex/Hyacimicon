//! 角色养成中的光锥编号与叠影等级。

use std::num::NonZeroU16;

/// 对应 4.8.0 `EquipmentConfig.EquipmentID` 的非零光锥编号。
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LightConeId(NonZeroU16);

impl LightConeId {
    /// 无可取代的东西。
    pub const SOMETHING_IRREPLACEABLE: Self = Self::new(23002).unwrap();
    /// 只需等待。
    pub const PATIENCE_IS_ALL_YOU_NEED: Self = Self::new(23006).unwrap();
    /// 比阳光更明亮的。
    pub const BRIGHTER_THAN_THE_SUN: Self = Self::new(23015).unwrap();
    /// 偏偏希望无价。
    pub const YET_HOPE_IS_PRICELESS: Self = Self::new(23028).unwrap();
    /// 回到大地的飞行。
    pub const A_GROUNDED_ASCENT: Self = Self::new(23034).unwrap();
    /// 将光阴织成金。
    pub const TIME_WOVEN_INTO_GOLD: Self = Self::new(23036).unwrap();
    /// 如果时间是一朵花。
    pub const IF_TIME_WERE_A_FLOWER: Self = Self::new(23038).unwrap();
    /// 血火啊，燃烧前路。
    pub const FLAME_OF_BLOOD_BLAZE_MY_PATH: Self = Self::new(23039).unwrap();
    /// 谎言在风中飘扬。
    pub const LIES_DANCE_ON_THE_BREEZE: Self = Self::new(23043).unwrap();
    /// 黎明恰如此燃烧。
    pub const THUS_BURNS_THE_DAWN: Self = Self::new(23044).unwrap();
    /// 丹恒·腾荒专武（4.7 `EquipmentID = 23051`）。
    pub const PERMANSOR_TERRAE_SIGNATURE: Self = Self::new(23051).unwrap();
    /// 爻光专武（4.7 `EquipmentID = 23054`）。
    pub const YAO_GUANG_SIGNATURE: Self = Self::new(23054).unwrap();
    /// 不死途专武（4.7 `EquipmentID = 23056`）。
    pub const ASHVEIL_SIGNATURE: Self = Self::new(23056).unwrap();
    /// 记一位星神的陨落。
    pub const ON_THE_FALL_OF_AN_AEON: Self = Self::new(24000).unwrap();
    /// 黑塔商店欢愉五星（4.7 `EquipmentID = 24006`）。
    pub const ELATION_HERTA_SHOP: Self = Self::new(24006).unwrap();
    /// 舞！舞！舞！。
    pub const DANCE_DANCE_DANCE: Self = Self::new(21018).unwrap();
    /// 等价交换。
    pub const QUID_PRO_QUO: Self = Self::new(21021).unwrap();
    /// 铭记于心的约定。
    pub const INDELIBLE_PROMISE: Self = Self::new(21042).unwrap();
    /// 欢愉活动四星（4.7 `EquipmentID = 22009`）。
    pub const ELATION_EVENT: Self = Self::new(22009).unwrap();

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
