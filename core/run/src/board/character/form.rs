//! 局内身份沿用原卡。形态、实际费用和商店档位在读取时从当前对局推导。
use crate::{CharacterId, board::S2RoleId};

/// 角色当前费用。4.8 S2 的有效值为一到五费和七费。
///
/// ```
/// use run_core::{board::{CharacterCost, ShopTier}};
/// let cost = CharacterCost::new(7).unwrap();
/// assert_eq!(cost.number(), 7);
/// assert_eq!(cost.shop_tier(), ShopTier::FIVE);
/// assert!(CharacterCost::new(6).is_none());
/// assert!(ShopTier::new(7).is_none());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharacterCost(u8);

impl CharacterCost {
    pub const ONE: Self = Self(1);
    pub const TWO: Self = Self(2);
    pub const THREE: Self = Self(3);
    pub const FOUR: Self = Self(4);
    pub const FIVE: Self = Self(5);
    pub const SEVEN: Self = Self(7);

    pub const fn new(number: u8) -> Option<Self> {
        match number {
            1..=5 | 7 => Some(Self(number)),
            _ => None,
        }
    }
    pub const fn number(self) -> u8 {
        self.0
    }
    /// 采购专员和普通发牌使用同一商店概率档。
    pub const fn shop_tier(self) -> ShopTier {
        match self {
            Self::SEVEN => ShopTier::FIVE,
            _ => ShopTier(self.0),
        }
    }

    /// 普通升费只能从一到四费升到相邻费用。
    pub(crate) fn next_regular(self) -> Option<Self> {
        (self.0 < 5).then_some(Self(self.0 + 1))
    }
}

/// 商店的五档抽取概率。档位从一开始，数组下标从零开始。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShopTier(u8);
impl ShopTier {
    pub const FOUR: Self = Self(4);
    pub const FIVE: Self = Self(5);

    pub const fn new(number: u8) -> Option<Self> {
        match number {
            1..=5 => Some(Self(number)),
            _ => None,
        }
    }
    pub const fn number(self) -> u8 {
        self.0
    }
    pub fn index(self) -> usize {
        usize::from(self.0 - 1)
    }
    pub(crate) fn from_index(index: usize) -> Self {
        [Self(1), Self(2), Self(3), Self::FOUR, Self::FIVE][index]
    }
}

/// 稳定的牌库条目。阿哈改变形态仍从同一条目预留和退还库存。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PoolEntryId(CharacterId);
impl PoolEntryId {
    pub(crate) fn index(self) -> usize {
        self.0.index()
    }
    pub fn character(self) -> CharacterId {
        self.0
    }
}
impl CharacterId {
    pub fn pool_entry(self) -> PoolEntryId {
        PoolEntryId(self)
    }
}

/// 对局当前的角色形态。未绑定 S2 图鉴的自定义角色也有费用和牌库条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterForm {
    pub character: CharacterId,
    pub role: Option<S2RoleId>,
    pub cost: CharacterCost,
}

impl CharacterForm {
    /// 按当前形态读取图鉴编号与实际费用。光环和持有计数继续关联原有 [CharacterId]。
    pub(crate) fn current(
        catalog: &crate::board::CharacterCatalog,
        character: CharacterId,
        cost: CharacterCost,
    ) -> CharacterForm {
        let role = catalog.s2_role(character).map(|id| match (id, cost) {
            (151112, CharacterCost::FIVE) => S2RoleId(151122),
            (151112, CharacterCost::SEVEN) => S2RoleId(151132),
            _ => S2RoleId(id),
        });
        CharacterForm {
            character,
            role,
            cost,
        }
    }
}
