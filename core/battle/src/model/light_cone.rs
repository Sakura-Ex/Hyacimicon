use std::num::NonZeroU16;

/// 对应 4.8.0 `EquipmentConfig.EquipmentID` 的非零光锥编号。
///
/// 编号可用于查表和推断星级。是否有安装规则由本场目录决定。
///
/// ```
/// use battle_core::model::LightConeId;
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

impl std::fmt::Display for LightConeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.raw().fmt(f)
    }
}
