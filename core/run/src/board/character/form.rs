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
    /// 一费角色。
    pub const ONE: Self = Self(1);
    /// 二费角色。
    pub const TWO: Self = Self(2);
    /// 三费角色。
    pub const THREE: Self = Self(3);
    /// 四费角色，含初始形态的阿哈。
    pub const FOUR: Self = Self(4);
    /// 五费角色，含升费后的阿哈。
    pub const FIVE: Self = Self(5);
    /// 升格后的七费阿哈，发牌使用五费档。
    pub const SEVEN: Self = Self(7);

    /// 校验实际费用。一至五费和七费返回对应值，其他值返回 `None`。
    pub const fn new(number: u8) -> Option<Self> {
        match number {
            1..=5 | 7 => Some(Self(number)),
            _ => None,
        }
    }
    /// 返回游戏中的实际费用，七费按 7 返回。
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
    /// 四费抽取档。
    pub const FOUR: Self = Self(4);
    /// 五费抽取档，包含当前按五费概率发放的七费角色。
    pub const FIVE: Self = Self(5);

    /// 将一至五档转成商店档位。超出范围返回 `None`。
    pub const fn new(number: u8) -> Option<Self> {
        match number {
            1..=5 => Some(Self(number)),
            _ => None,
        }
    }
    /// 返回从 1 起算的档位。
    pub const fn number(self) -> u8 {
        self.0
    }
    /// 返回在五档概率数组中的零基下标。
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
    /// 取得这份库存对应的原卡定义编号。
    pub fn character(self) -> CharacterId {
        self.0
    }
}
impl CharacterId {
    /// 取得采购、预留和退牌使用的稳定牌库条目。
    pub fn pool_entry(self) -> PoolEntryId {
        PoolEntryId(self)
    }
}

/// 对局当前的角色形态。未绑定 S2 图鉴的自定义角色也有费用和牌库条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterForm {
    /// 本局的原卡定义，升费时保持原值。
    pub character: CharacterId,
    /// 当前形态的 S2 角色编号。自定义目录未绑定角色时为 `None`。
    pub role: Option<S2RoleId>,
    /// 计算购买、出售和战斗名单时使用的当前费用。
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
