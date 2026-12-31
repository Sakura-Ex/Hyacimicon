use crate::event::RunEvent;
use crate::generated_run_catalog::economy::{
    AFFIX_COUNTS, DIFFICULTY_STAGES, INVESTMENT_THRESHOLDS,
};
use crate::generated_run_catalog::economy::{HIGHER_XP_DIFFICULTY, XP_TO_NEXT};
mod division;
mod effects;
pub use division::LevelRatios;
pub use effects::ShopEffects;
mod aha;
pub use aha::{AhaProduct, AhaShopWeights, Miracle, ShopOffer};
mod chamber;
mod investment;
mod pool;
use crate::{CharacterId, Position, RunState, Unit, UnitId};
pub use pool::CardPool;

use crate::{CharacterCost, ShopTier};

pub(crate) enum DealTarget {
    // 采购专员使用普通商店概率档，最高档包含七费阿哈。
    ShopTier(ShopTier),
    ExactCost(CharacterCost),
}

/// 定向发牌和普通发牌在预留之前确定抽取范围，库存计数与实际抽取共用该范围。
#[derive(Clone, Copy)]
enum DrawGroup {
    Tier(ShopTier),
    OriginalFive,
    OnlySeven,
    Empty,
}
impl DrawGroup {
    fn tier(self) -> ShopTier {
        match self {
            Self::Tier(tier) => tier,
            _ => ShopTier::FIVE,
        }
    }
}
impl RunState {
    fn draw_group(&self, target: DealTarget) -> DrawGroup {
        let ascended = || {
            self.moon_lord_progress()
                .is_some_and(|p| p.cost == CharacterCost::SEVEN.number())
        };
        match target {
            DealTarget::ShopTier(tier) => DrawGroup::Tier(tier),
            DealTarget::ExactCost(CharacterCost::FIVE) if ascended() => DrawGroup::OriginalFive,
            DealTarget::ExactCost(CharacterCost::SEVEN) => {
                if ascended() {
                    DrawGroup::OnlySeven
                } else {
                    DrawGroup::Empty
                }
            }
            DealTarget::ExactCost(cost) => DrawGroup::Tier(cost.shop_tier()),
        }
    }
}

use crate::generated_run_catalog::economy::COST_ODDS;
pub use crate::generated_run_catalog::economy::{SHOP_REFRESH_PRICE, SHOP_XP_PRICE};

// 调高目标费用，其余费用按原比例重新分配，累计取整后作差确保总和为 100。
fn boost_cost(base: [u8; 5], target: usize, by: u8) -> [u8; 5] {
    let selected = base[target];
    if selected == 100 || by == 0 {
        return base;
    }
    let increased = selected.saturating_add(by).min(100);
    let mut seen = 0_u16;
    let mut assigned = 0_u16;
    std::array::from_fn(|tier| {
        if tier == target {
            return increased;
        }
        seen += u16::from(base[tier]);
        let share = seen * u16::from(100 - increased) / u16::from(100 - selected);
        let points = share - assigned;
        assigned = share;
        points as u8
    })
}

// 费用轮换先翻倍，再加花园提供的五费百分点。相同组合跨局共用，首次出现时计算。
type LevelOdds = [[u8; 5]; COST_ODDS.len()];
static MODIFIED_ODDS: [[std::sync::OnceLock<LevelOdds>; 101]; 6] =
    [const { [const { std::sync::OnceLock::new() }; 101] }; 6];

/// S2 货币战争难度。已知难度直接使用关联常量，外部编号通过 [TryFrom] 转换。
///
/// ```
/// use run_core::Difficulty;
/// assert_eq!(Difficulty::A4.xp_to_next(5), Some(16));
/// assert_eq!(Difficulty::A5.xp_to_next(5), Some(20));
/// assert_eq!(Difficulty::try_from(5), Ok(Difficulty::A5));
/// assert!(Difficulty::try_from(10).is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Difficulty(u8);

impl TryFrom<u8> for Difficulty {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0..=8 => Ok(Self(value)),
            _ => Err("difficulty must be between A0 and A8"),
        }
    }
}

impl Difficulty {
    pub const A0: Self = Self(0);
    pub const A1: Self = Self(1);
    pub const A2: Self = Self(2);
    pub const A3: Self = Self(3);
    pub const A4: Self = Self(4);
    pub const A5: Self = Self(5);
    pub const A6: Self = Self(6);
    pub const A7: Self = Self(7);
    pub const A8: Self = Self(8);

    // 20601 的脚本缺失。增量按原高难度曲线与 4.8 基础表之差暂定。
    const HIGHER_XP_TO_NEXT: [u32; 9] = {
        let mut xp = XP_TO_NEXT;
        let extra = [0, 0, 0, 0, 4, 4, 4, 12, 12];
        let mut i = 0;
        while i < xp.len() {
            xp[i] += extra[i];
            i += 1;
        }
        xp
    };

    pub(crate) fn xp_curve(self) -> &'static [u32; 9] {
        if self.0 >= HIGHER_XP_DIFFICULTY {
            &Self::HIGHER_XP_TO_NEXT
        } else {
            &XP_TO_NEXT
        }
    }

    /// 从指定商店等级升到下一级所需的总经验。封顶或无效等级返回 None。
    pub fn xp_to_next(self, shop_level: u8) -> Option<u32> {
        self.xp_curve()
            .get(usize::from(shop_level.checked_sub(1)?))
            .copied()
    }
}

/// 一局实际使用的 S2 大难度和小难度。小难度从 1 起算。
///
/// ```
/// use run_core::{Difficulty, DifficultyStage};
/// let stage = Difficulty::A5.stage(10).ok_or("invalid stage")?;
/// assert_eq!(stage.id(), Some(20610));
/// assert_eq!(DifficultyStage::try_from(20610)?, stage);
/// assert!(Difficulty::A4.stage(8).is_none());
/// let extended = Difficulty::A8.stage(21).ok_or("invalid stage")?;
/// assert_eq!(extended.enemy_difficulty(), 93);
/// assert_eq!(extended.id(), None);
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DifficultyStage {
    difficulty: Difficulty,
    progress: u32,
}

impl Difficulty {
    fn stages(self) -> &'static [(u32, u32)] {
        DIFFICULTY_STAGES[usize::from(self.0)]
    }

    /// 已有配置记录的小难度数量。A8 还可继续向上扩展。
    pub fn configured_stage_count(self) -> u32 {
        self.stages().len() as u32
    }

    /// 小难度序号从 1 起算。A0 至 A7 按配置限制，A8 接受任意正 u32。
    pub fn stage(self, progress: u32) -> Option<DifficultyStage> {
        (progress != 0 && (self == Self::A8 || progress <= self.configured_stage_count()))
            .then_some(DifficultyStage {
                difficulty: self,
                progress,
            })
    }

    pub(crate) fn at_least(self, other: Self) -> bool {
        self.0 >= other.0
    }

    /// 本场最低进度百分比。零表示没有额外失血和遭遇奖励门槛。
    pub fn minimum_progress(self, kind: crate::route::NodeKind) -> u8 {
        use crate::route::NodeKind::*;
        match kind {
            Boss if self.at_least(Self::A3) => 33,
            Encounter if self.at_least(Self::A4) => 25,
            _ => 0,
        }
    }

    /// 一次致命攻击的基础行动值惩罚。守阵者等免除效果由战斗侧逐个判定。
    pub fn revival_penalty(self) -> u8 {
        if self.at_least(Self::A3) { 35 } else { 15 }
    }

    // GridFightDivisionStage 20801 起启用狂化，同时开放恶意狂化词缀。
    pub(crate) fn has_fury(self) -> bool {
        self.at_least(Self::A7)
    }

    pub(crate) fn affix_count(self) -> usize {
        usize::from(AFFIX_COUNTS[usize::from(self.0)])
    }

    // 4.8 GridFightDivisionStage.BinaryNodeDiffAddRule → GridFightBinaryDiffAddRule。
    pub(crate) fn encounter_bonus(self, grade: u8) -> i16 {
        let row = match self {
            Self::A0 | Self::A1 => return 0,
            Self::A2 | Self::A3 => [0, 5, 10, 20],
            _ => [0, 10, 20, 30],
        };
        row[usize::from(grade - 1)]
    }

    pub(crate) fn investment_difficulty_rate(self) -> i16 {
        let [first, second] = INVESTMENT_THRESHOLDS;
        if self.0 >= second {
            3
        } else if self.0 >= first {
            1
        } else {
            0
        }
    }
    #[cfg(feature = "diagnostics")]
    pub(crate) fn level(self) -> u8 {
        self.0
    }
    pub(crate) fn first_stage(self) -> DifficultyStage {
        DifficultyStage {
            difficulty: self,
            progress: 1,
        }
    }
}

impl DifficultyStage {
    /// 所属大难度，决定升级经验。
    pub fn difficulty(self) -> Difficulty {
        self.difficulty
    }

    /// 当前大难度内的小难度序号。
    pub fn progress(self) -> u32 {
        self.progress
    }

    /// GridFightDivisionInfo.ID。表外的 A8 小难度没有配置编号。
    pub fn id(self) -> Option<u32> {
        self.difficulty
            .stages()
            .get((self.progress - 1) as usize)
            .map(|&(id, _)| id)
    }

    /// 敌人基础难度，不含当局临时修正。A8 每进入新一组十级时增加 4，其余每级增加 1。
    pub fn enemy_difficulty(self) -> u64 {
        let rows = self.difficulty.stages();
        let offset = self.progress - 1;
        if self.difficulty == Difficulty::A8 {
            let offset = u64::from(offset);
            u64::from(rows[0].1) + offset + 3 * (offset / 10)
        } else {
            u64::from(rows[offset as usize].1)
        }
    }
}

impl TryFrom<u32> for DifficultyStage {
    type Error = &'static str;

    fn try_from(id: u32) -> Result<Self, Self::Error> {
        for (index, rows) in DIFFICULTY_STAGES.iter().enumerate() {
            if let Some(offset) = rows.iter().position(|&(v, _)| v == id) {
                return Ok(Self {
                    difficulty: Difficulty(index as u8),
                    progress: offset as u32 + 1,
                });
            }
        }
        Err("unknown S2 difficulty stage")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyXpError {
    PendingShopRewards,
    AtLevelCap,
    InsufficientHealth,
    InsufficientCoins,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    PendingShopRewards,
    ShopBlocked,
    EmptyOffer,
    InsufficientCoins,
    BenchFull,
    UnsupportedMiracle,
    InsufficientCandidates,
    MissingCardPool,
}

/// 本次手动刷新的支付方式。零价优惠保留两类免费次数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPayment {
    Coins(u32),
    EnvironmentCredit,
    /// 千星商会六档专用手刷，独立于普通免费次数。
    ChamberCredit,
    ShopCredit,
    ZeroPrice,
}

/// 刷新完成后立即开战时的经济预览。奖励在扣款后入账。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshPreview {
    pub payment: RefreshPayment,
    pub bonus: u32,
    /// 本次实际支付金币后获得的商店经验，满级时由商店封顶。
    pub shop_xp: u32,
    pub employee_projector: bool,
    pub balance: u32,
    pub interest: u32,
}

impl RefreshPayment {
    /// 本次实际扣款，未扣除返奖。
    pub fn charge(self) -> u32 {
        match self {
            Self::Coins(amount) => amount,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Shop {
    stage: DifficultyStage,
    offers: Box<[Option<CharacterId>]>,
    // 供不应求占据的原始货位。普通空格和已买走的商品都不在其中。
    sold_out: Vec<usize>,
    // 普通货架为空，出现二星商品时才按货位记录星级。
    offer_stars: Vec<u8>,
    // 六星商会在发牌时确定一星标价，阵容变化不重算已展示的价格。
    discounted: Vec<usize>,
    aha_offer: Option<AhaProduct>,
    aha_weights: [AhaShopWeights; 2],
    locked: bool,
    effects: ShopEffects,
    pub(crate) miracle_ready: bool,
    last_lineup: Vec<CharacterId>,
}

impl Shop {
    fn stars(&self, index: usize) -> u8 {
        self.offer_stars.get(index).copied().unwrap_or(1)
    }

    fn offered_unit(&self, index: usize, character: CharacterId) -> Unit {
        Unit {
            character,
            stars: self.stars(index),
        }
    }

    /// 先归还上轮库存，再按原始下标独立判定供不应求。所有发牌方式共用本轮占位。
    fn begin_refresh(
        &mut self,
        pool: &mut CardPool,
        shortage: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        for (index, &offer) in self.offers.iter().enumerate() {
            if let Some(id) = offer {
                pool.return_copies(id, self.offered_unit(index, id).copies());
            }
        }
        self.offers.fill(None);
        self.sold_out.clear();
        if shortage {
            self.sold_out
                .extend((0..self.offers.len()).filter(|_| below(10) == 0));
        }
        self.offer_stars.clear();
        self.discounted.clear();
        self.aha_offer = None;
        self.locked = false;
    }

    pub(crate) fn empty(size: usize) -> Self {
        Self {
            stage: Difficulty::A5.first_stage(),
            locked: false,
            effects: ShopEffects::default(),
            miracle_ready: false,
            last_lineup: Vec::new(),
            offer_stars: Vec::new(),
            discounted: Vec::new(),
            sold_out: Vec::new(),
            aha_offer: None,
            aha_weights: [AhaShopWeights::default(); 2],
            offers: vec![None; size].into(),
        }
    }
}

impl RunState {
    /// 返回角色商品的定义和星级。空位、阿哈道具和神迹均返回 None。
    pub fn shop_unit(&self, index: usize) -> Option<Unit> {
        let character = self.shop.offers.get(index).copied().flatten()?;
        Some(self.shop.offered_unit(index, character))
    }

    /// 单个角色货位的价格。满席合成可能还需购买另一个同名同星货位。
    pub fn shop_unit_price(&self, index: usize) -> Option<u32> {
        let mut unit = self.shop_unit(index)?;
        if self.shop.discounted.contains(&index) {
            unit.stars = 1;
        }
        Some(unit.purchase_price(self.actual_cost(unit.character)))
    }

    pub(crate) fn require_shop_ready(&self) -> Result<(), PurchaseError> {
        if self.has_pending_shop_rewards() {
            return Err(PurchaseError::PendingShopRewards);
        }
        Ok(())
    }

    /// 购买指定货位的角色，返回合成后存活的实例。
    /// 需要同时结算升级发牌时用 [Self::buy_shop_offer_with]，后续合成可能改变存活实例。
    pub fn buy_shop_offer(&mut self, index: usize) -> Result<UnitId, PurchaseError> {
        self.require_shop_ready()?;
        if self.shop_actions_blocked() {
            return Err(PurchaseError::ShopBlocked);
        }
        let offer = self.shop_unit(index).ok_or(PurchaseError::EmptyOffer)?;
        let character = offer.character;
        let cost = self.actual_cost(character);
        let promote = self
            .effects
            .purchase_stars(cost.number())
            .filter(|_| Some(character) != self.traits.single_star_aha());
        let mut actual = offer;
        if let Some(stars) = promote {
            actual.stars = actual
                .stars
                .max(stars.min(self.catalog.get(character).max_stars));
        }
        let (unit, count) =
            self.purchase_character(index, actual, self.shop_unit_price(index).unwrap())?;
        if promote.is_some() {
            if let Some(pool) = &mut self.pool {
                pool.claim_reward_copies(character, actual.copies().saturating_sub(offer.copies()));
            }
            if self.effects.finish_purchase_promotion(cost.number())
                && let Some(pool) = &mut self.pool
            {
                pool.exclude_from_shop(character);
            }
        }

        if cost == CharacterCost::FIVE {
            return Ok(self.apply_five_cost_purchase(character, unit, count));
        }
        Ok(unit)
    }

    /// 成交后返回存活实例，以及这次实际买下的张数。
    fn purchase_character(
        &mut self,
        index: usize,
        offer: Unit,
        price: u32,
    ) -> Result<(UnitId, u32), PurchaseError> {
        let Unit { character, stars } = offer;
        let max_stars = self.catalog.get(character).max_stars;
        let cost = self.character_cost(character);
        if self.coins() < price {
            return Err(PurchaseError::InsufficientCoins);
        }
        if let Some(body) = self.moon_lord_body(character) {
            self.pay_for_units(cost, 1, price)?;
            self.shop.offers[index] = None;
            if let Some(pool) = &mut self.pool {
                pool.return_copies(character, offer.copies());
            }
            self.dispatch(RunEvent::CardAcquired {
                character,
                count: 1,
            });
            self.absorb_moon_lord();
            return Ok((body, 1));
        }
        let empty = self.bench().iter().position(Option::is_none);
        let (first, second) = if stars >= max_stars {
            (None, None)
        } else {
            let mut copies = self.positioned_copies(character, stars);
            (copies.next(), copies.next())
        };
        if let Some(slot) = empty {
            self.pay_for_units(cost, 1, price)?;
            let bought = self.insert_reserved_unit(offer);
            self.write_position(Position::Bench(slot), Some(bought));

            self.shop.offers[index] = None;
            let (Some(first), Some(second)) = (first, second) else {
                return Ok((bought, 1));
            };
            // 新买的角色进入备战席后，三个位置共同决定保留实例。
            let promoted = self.merge_three([first, second, (Position::Bench(slot), bought)]);
            return Ok((self.finish_promotion(promoted, character), 1));
        }

        // 满席的商店材料直接参与升星，没有临时站位或实例。
        let promoted = first.ok_or(PurchaseError::BenchFull)?;
        let (_, keep) = promoted;
        if let Some((position, consumed)) = second {
            self.pay_for_units(cost, 1, price)?;
            self.consume_promotion_material(keep, position, consumed);
        } else {
            let other = self
                .offers()
                .iter()
                .enumerate()
                .find(|(i, other)| {
                    *i != index && **other == Some(character) && self.shop.stars(*i) == stars
                })
                .map(|(i, _)| i)
                .ok_or(PurchaseError::BenchFull)?;
            let extra = self.shop_unit_price(other).unwrap();
            self.pay_for_units(cost, 2, price.saturating_add(extra))?;
            self.shop.offers[other] = None;
        }

        self.shop.offers[index] = None;
        let count: u32 = if second.is_some() { 1 } else { 2 };
        if let Some(pool) = &mut self.pool {
            pool.acquire_reserved(character, count.saturating_mul(offer.copies()));
        }
        self.dispatch(RunEvent::CardAcquired { character, count });
        self.promote_unit(promoted);
        Ok((self.finish_promotion(promoted, character), count))
    }

    pub(crate) fn positioned_copies(
        &self,
        character: CharacterId,
        stars: u8,
    ) -> impl Iterator<Item = (Position, UnitId)> + '_ {
        self.field()
            .iter()
            .enumerate()
            .map(|(i, id)| (Position::Field(i), *id))
            .chain(
                self.board
                    .reserve_positions()
                    .map(|pos| (pos, self.available_reserve(pos))),
            )
            .filter_map(move |(pos, slot)| {
                let id = slot?;
                let unit = self.unit(id);
                (unit.character == character && unit.stars == stars && !self.is_summoned(id))
                    .then_some((pos, id))
            })
    }

    pub(crate) fn consume_promotion_material(
        &mut self,
        keep: UnitId,
        position: Position,
        consumed: UnitId,
    ) {
        self.merge_equipment(keep, &[consumed]);
        self.write_position(position, None);
        self.remove_reserved_unit(consumed);
    }

    pub(crate) fn promote_unit(&mut self, (position, unit): (Position, UnitId)) {
        self.unit_mut(unit).stars += 1;
        self.dispatch(RunEvent::Promoted { unit, position });
    }

    fn merge_three(&mut self, mut copies: [(Position, UnitId); 3]) -> (Position, UnitId) {
        copies.sort_unstable_by_key(|(position, _)| *position);
        let [survivor, (pos_b, b), (pos_c, c)] = copies;
        let (_, keep) = survivor;
        self.merge_equipment(keep, &[b, c]);
        for (position, id) in [(pos_b, b), (pos_c, c)] {
            self.write_position(position, None);
            self.remove_reserved_unit(id);
        }
        self.promote_unit(survivor);
        survivor
    }

    pub(crate) fn finish_promotion(
        &mut self,
        mut promoted: (Position, UnitId),
        character: CharacterId,
    ) -> UnitId {
        loop {
            let unit = self.unit(promoted.1);
            if unit.stars >= self.catalog.get(character).max_stars {
                break;
            }
            let pair = {
                let mut others = self
                    .positioned_copies(character, unit.stars)
                    .filter(|&(_, id)| id != promoted.1);
                others.next().zip(others.next())
            };
            let Some((a, b)) = pair else { break };
            promoted = self.merge_three([promoted, a, b]);
        }
        // 一次连升可能经过三星直达四星，只检查最后保留的实例。
        self.dispatch(RunEvent::MergesFinished(promoted.1));
        promoted.1
    }

    /// 当前局面的商店经验档。未指定时沿用 A5 曲线。
    pub fn difficulty(&self) -> Difficulty {
        self.shop.stage.difficulty
    }

    /// 当前局面的完整难度，默认 A5 的第 1 级。
    pub fn difficulty_stage(&self) -> DifficultyStage {
        self.shop.stage
    }

    /// 选择大难度的第 1 级。恢复具体进度时使用 [Self::set_difficulty_stage]。
    pub fn set_difficulty(&mut self, difficulty: Difficulty) -> bool {
        self.set_difficulty_stage(difficulty.first_stage())
    }

    /// 指定完整难度。若当前经验已达到新门槛，保留原有难度和进度并返回 false。
    pub fn set_difficulty_stage(&mut self, stage: DifficultyStage) -> bool {
        if stage
            .difficulty
            .xp_to_next(self.shop_level())
            .is_some_and(|xp| self.shop_experience() >= xp)
        {
            return false;
        }
        self.shop.stage = stage;
        true
    }

    /// 当前等级的一至五费百分比。
    pub fn shop_cost_odds(&self) -> &[u8; 5] {
        self.odds_at_level(self.shop_level())
    }
    pub(crate) fn odds_at_level(&self, level: u8) -> &[u8; 5] {
        let level = usize::from(level - 1);
        let rotation = self.rotation_cost();
        let five = self.garden_five_cost();
        if rotation.is_none() && five == 0 {
            return &COST_ODDS[level];
        }
        let index = rotation.map_or(0, usize::from);
        &MODIFIED_ODDS[index][usize::from(five)].get_or_init(|| {
            COST_ODDS.map(|base| {
                let odds = if let Some(cost) = rotation {
                    let target = usize::from(cost - 1);
                    boost_cost(base, target, base[target])
                } else {
                    base
                };
                boost_cost(odds, 4, five)
            })
        })[level]
    }

    /// 根据 0..100 的均匀抽样返回费用 1..=5，可独立用于仅模拟费用的场景。
    pub fn roll_shop_cost(&self, roll: u8) -> u8 {
        debug_assert!(roll < 100);
        ShopTier::from_index(crate::sampling::weighted_index(
            self.shop_cost_odds(),
            usize::from(roll),
        ))
        .number()
    }

    pub fn shop_locked(&self) -> bool {
        self.shop.locked
    }

    pub fn set_shop_locked(&mut self, locked: bool) {
        self.shop.locked = locked;
    }

    /// 回合自动刷新。锁店只保留一次货架，空货位也原样保留。
    pub fn auto_refresh_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.automatic_deal(false, below);
    }

    pub(crate) fn automatic_deal(&mut self, entry: bool, mut below: impl FnMut(usize) -> usize) {
        if self.shop.locked {
            self.shop.locked = false;
            return;
        }
        if self.pool.is_some()
            && let Some(protected) = self.deal(self.shop_level(), entry, &mut below)
        {
            self.upgrade_moon_lord_offers(protected, below);
        }
    }

    /// 以普通手动刷新价格重新发牌。局面需要关联牌库。
    pub fn buy_shop_refresh(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        self.buy_shop_refresh_at(SHOP_REFRESH_PRICE, below)
    }

    /// 传入其他折扣后的价格。零价手刷保留免费余额，106 由所选口径决定是否计次。
    pub fn buy_shop_refresh_at(
        &mut self,
        price: u32,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let purchase = self.manual_refresh_purchase(price)?;
        let boosted = purchase.preview.payment == RefreshPayment::ChamberCredit;
        purchase.apply(self);
        self.companion.refresh();
        self.deal_shop(self.shop_level(), &mut below);
        if boosted {
            self.roll_chamber_stars(&mut below);
        }
        self.resolve_shop_rewards(below);
        Ok(())
    }

    /// 先退回所有未购买的货位，再从本局牌库发牌。
    pub fn refresh_shop(&mut self, below: impl FnMut(usize) -> usize) {
        if !self.shop_actions_blocked() && !self.has_pending_shop_rewards() {
            self.deal_shop(self.shop_level(), below);
        }
    }

    // 升级奖励在付款完成后发放。跨级时每轮沿用触发它的等级和二星概率。
    pub(crate) fn roll_hole(&mut self, draw: crate::effect::Draw<'_>) {
        self.companion.hole = None;
        if matches!(self.companion.effect(), 105003 | 105004) && draw(100) < 10 {
            let n = self.offers().iter().flatten().count();
            if n > 0 {
                self.companion.hole = self
                    .offers()
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.is_some())
                    .nth(draw(n))
                    .map(|(i, _)| i);
            }
        }
    }
    pub(crate) fn buy_with_companion(
        &mut self,
        i: usize,
        draw: crate::effect::Draw<'_>,
    ) -> Result<(), PurchaseError> {
        let cost = self.shop_unit(i).map(|u| self.actual_cost(u.character));
        self.buy_shop_offer(i)?;
        if self.companion.hole == Some(i) {
            self.companion.hole = None;
            let tier = if self.companion.effect() == 105004 {
                CharacterCost::new(self.companion.plane + 2)
            } else {
                cost
            };
            let group = self.draw_group(DealTarget::ExactCost(tier.expect("purchased cost")));
            if let Some(pool) = &mut self.pool
                && pool.available(group) > 0
                && self.shop.offers[i].is_none()
            {
                self.shop.offers[i] = Some(pool.draw_group(group, draw));
                if let Some(stars) = self.shop.offer_stars.get_mut(i) {
                    *stars = 1;
                }
            }
        }
        Ok(())
    }
    fn deal_shop(&mut self, level: u8, below: impl FnMut(usize) -> usize) -> Option<usize> {
        self.deal(level, false, below)
    }
    fn deal(&mut self, level: u8, entry: bool, below: impl FnMut(usize) -> usize) -> Option<usize> {
        if let Some(target) = self.advance_refresh_tier() {
            self.deal_targeted(level, target, below);
            None
        } else {
            Some(self.refresh_with_guaranteed(level, &[], entry, below))
        }
    }

    fn refresh_with_guaranteed(
        &mut self,
        level: u8,
        guaranteed: &[CharacterId],
        entry: bool,
        mut below: impl FnMut(usize) -> usize,
    ) -> usize {
        let odds = *self.odds_at_level(level);
        let floor = self.chamber_floor(level);
        let chamber = entry && self.chamber_rank() >= 3;
        let stars = self.aha_stars();
        let lord = self.traits.active_moon_lord();
        let single = self.traits.single_star_aha();
        let shortage = self.has_affix(crate::affix::SHORTAGE);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool, shortage, &mut below);
        let mut shelf = self
            .environment
            .as_mut()
            .and_then(|a| a.two_star_shelf_mut());
        if let Some(s) = &mut shelf {
            s.begin_deal();
            self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        }
        for (i, &character) in guaranteed.iter().enumerate() {
            self.shop.reserve_slot(i, character, pool);
        }
        let n = guaranteed.len();
        let mut protected = n + self.shop.reserve_last_lineup(pool, n, &mut below);
        if chamber
            && let Some(floor) = floor
            && protected < self.shop.offers.len()
            && !self.shop.sold_out.contains(&protected)
            && !self.shop.offers[..protected]
                .iter()
                .flatten()
                .any(|&ch| self.catalog.get(ch).innate_traits.contains(&floor.trait_id))
            && let Some(ch) = pool.deal_chamber(&odds, floor, true, &mut below)
        {
            self.shop.offers[protected] = Some(ch);
            protected += 1;
        }
        for (index, offer) in self.shop.offers.iter_mut().enumerate().skip(protected) {
            if self.shop.sold_out.contains(&index) {
                continue;
            }
            if index == aha::AHA_SLOT {
                self.shop.aha_offer = AhaProduct::draw(
                    lord,
                    self.shop.miracle_ready,
                    stars,
                    &self.shop.aha_weights,
                    &self.items,
                    &mut below,
                );
                if self.shop.aha_offer.is_some() {
                    *offer = None;
                    continue;
                }
            }
            *offer = if let Some(floor) = floor {
                pool.deal_chamber(&odds, floor, false, &mut below)
            } else {
                pool.deal(&odds, &mut below)
            };
            if let Some(s) = &shelf {
                self.shop.offer_stars[index] =
                    s.reserve_stars(index, *offer, single, pool, &mut below);
            }
        }
        self.roll_investment_stars(level, protected, single, &mut below);
        self.dispatch(RunEvent::OffersDealt { draw: &mut below });
        protected
    }

    /// 商店变绿先正常发牌，再为每个二星商品补扣两份库存。
    pub(crate) fn refresh_two_star_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.shop.miracle_ready = false;
        // 奇迹已经成交，触发的发牌与手动刷新限制分开处理。
        self.deal_shop(self.shop_level(), below);
        let single = self.traits.single_star_aha();
        let pool = self.pool.as_mut().unwrap();
        self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        for (slot, stars) in self.shop.offers.iter().zip(&mut self.shop.offer_stars) {
            if let Some(ch) = *slot
                && *stars == 1
                && Some(ch) != single
                && self.catalog.get(ch).max_stars >= 2
            {
                *stars = 2;
                pool.claim_reward_copies(ch, 2);
            }
        }
    }

    /// 神迹优先发指定费用的角色，缺牌时按本级其余费用的权重补位。
    pub(crate) fn refresh_shop_at_cost(
        &mut self,
        cost: CharacterCost,
        below: impl FnMut(usize) -> usize,
    ) {
        self.deal_targeted(self.shop_level(), DealTarget::ExactCost(cost), below)
    }
    fn deal_targeted(
        &mut self,
        level: u8,
        target: DealTarget,
        mut below: impl FnMut(usize) -> usize,
    ) {
        let group = self.draw_group(target);
        let mut odds = *self.odds_at_level(level);
        let shortage = self.has_affix(crate::affix::SHORTAGE);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool, shortage, &mut below);
        let mut available = pool.available(group);
        odds[group.tier().index()] = 0;
        for (i, offer) in self.shop.offers.iter_mut().enumerate() {
            if self.shop.sold_out.contains(&i) {
                continue;
            }
            *offer = if available > 0 {
                available -= 1;
                Some(pool.draw_group(group, &mut below))
            } else {
                pool.deal(&odds, &mut below)
            };
        }
        self.finish_fixed_shop(level, below);
    }
    // 定费发牌先留足整排角色，再从余牌补星。每整排推进一次环境的发牌序号。
    fn finish_fixed_shop(&mut self, level: u8, mut below: impl FnMut(usize) -> usize) {
        let single = self.traits.single_star_aha();
        if let Some(pool) = &mut self.pool
            && let Some(s) = self
                .environment
                .as_mut()
                .and_then(|a| a.two_star_shelf_mut())
        {
            s.begin_deal();
            for (i, &offer) in self.shop.offers.iter().enumerate() {
                self.shop
                    .offer_stars
                    .push(s.reserve_stars(i, offer, single, pool, &mut below));
            }
        }
        self.roll_investment_stars(level, 0, single, &mut below);
        self.dispatch(RunEvent::OffersDealt { draw: &mut below });
    }
    // 先发满货架，再从剩余库存中补齐二星。已升级、保底货位、低库存均跳过。
    fn roll_investment_stars(
        &mut self,
        level: u8,
        start: usize,
        single: Option<CharacterId>,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        self.apply_social_guarantee(level, start, below);
        let chance = self.effects.two_star_chance(level);
        let future = self.future_reinforcements();
        if chance == 0 && future[0].is_none() {
            return;
        }
        let Some(pool) = self.pool.as_mut() else {
            return;
        };
        self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        for (index, &offer) in self.shop.offers.iter().enumerate().skip(start) {
            let Some(ch) = offer else { continue };
            let spec = self.catalog.get(ch);
            if self.shop.offer_stars[index] == 1
                && Some(ch) != single
                && spec.max_stars >= 2
                && pool.remaining(ch) >= 2
                && ((matches!(spec.base_cost, 1 | 2)
                    && chance != 0
                    && below(100) < usize::from(chance))
                    || (future.contains(&Some(ch)) && below(100) < 33))
            {
                pool.reserve(ch, 2);
                self.shop.offer_stars[index] = 2;
            }
        }
    }

    /// 角色货架视图。阿哈商品、卖掉了和空位均为 None。完整货位见 [Self::shop_offer]。
    pub fn offers(&self) -> &[Option<CharacterId>] {
        &self.shop.offers
    }
    /// 改写成一星角色或清空货位，退回原商品占用的全部份数。
    pub fn set_offer(&mut self, index: usize, offer: Option<CharacterId>) {
        let old = self.shop.offers[index];
        self.shop.sold_out.retain(|&slot| slot != index);
        self.shop.discounted.retain(|&slot| slot != index);
        if index == aha::AHA_SLOT {
            self.shop.aha_offer = None;
        }
        if old == offer && self.shop.stars(index) == 1 {
            return;
        }

        if let Some(pool) = &mut self.pool {
            if let Some(id) = offer
                && old != offer
            {
                pool.reserve(id, 1);
            }
            if let Some(id) = old {
                let retained = u32::from(old == offer);
                pool.return_copies(id, self.shop.offered_unit(index, id).copies() - retained);
            }
        }
        if let Some(stars) = self.shop.offer_stars.get_mut(index) {
            *stars = 1;
        }
        self.shop.offers[index] = offer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::character as fixture_character;
    #[test]
    fn lock_preserves_a_partly_bought_shelf_for_one_auto_refresh() {
        let pool = crate::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let first = pool.character_id(1, 0);
        let last = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 2,
                field: 0,
                bench: 1,
            },
            pool,
        );
        assert!(!run.shop_locked());
        run.set_offer(0, Some(first));
        run.set_offer(1, Some(last));
        run.set_coins(1);
        run.set_shop_locked(true);
        run.buy_shop_offer(0).unwrap();
        assert!(run.shop_locked());
        assert_eq!(
            run.buy_shop_refresh(|_| panic!("insufficient coins")),
            Err(PurchaseError::InsufficientCoins)
        );
        assert!(run.shop_locked());
        run.auto_refresh_shop(|_| panic!("locked shelf should not draw"));
        assert!(!run.shop_locked());
        assert_eq!(run.offers(), &[None, Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
        run.auto_refresh_shop(|_| 0);
        assert_eq!(run.offers(), &[Some(first); 2]);
        assert_eq!(run.coins(), 0);

        run.set_shop_locked(true);
        run.buy_shop_refresh_at(0, |n| n - 1).unwrap();
        assert!(!run.shop_locked());
        assert_eq!(run.offers(), &[Some(last); 2]);
    }

    #[test]
    fn refresh_preview_preserves_lock_and_rejects_missing_stock() {
        let layout = crate::Layout {
            offers: 1,
            field: 1,
            bench: 1,
        };
        let catalog = crate::tests::catalog([1, 0, 0, 0, 0], 3);
        let mut run = RunState::empty(layout, catalog.clone());
        run.set_coins(20);
        assert_eq!(
            run.buy_shop_refresh(|_| unreachable!()),
            Err(PurchaseError::MissingCardPool)
        );
        assert_eq!(run.coins(), 20);
        let mut run = RunState::with_card_pool(layout, crate::CardPool::new(catalog));
        run.set_coins(20);
        run.set_shop_locked(true);
        let preview = run.preview_shop_refresh(2).unwrap();
        assert_eq!(preview.payment, crate::RefreshPayment::Coins(2));
        assert_eq!((preview.balance, preview.interest), (18, 1));
        assert!(run.shop_locked());
        assert_eq!(run.coins(), 20);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.coins(), preview.balance);
        assert!(!run.shop_locked());
    }

    #[test]
    fn manual_refresh_charges_once_and_preserves_stock_on_rejection() {
        let pool = crate::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let first = pool.character_id(1, 0);
        let last = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_offer(0, Some(first));
        run.set_coins(1);
        assert_eq!(
            run.buy_shop_refresh(|_| panic!("rejected refresh drew a random number")),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(first)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 30);

        run.buy_shop_refresh_at(1, |n| n - 1).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);

        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(first)]);

        run.set_coins(2);
        run.buy_shop_refresh(|n| n - 1).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
    }

    #[test]
    fn buying_xp_carries_excess_and_only_changes_future_draws() {
        let pool = crate::CardPool::new(crate::tests::catalog([1, 1, 1, 1, 1], 3));
        let current = pool.character_id(1, 0);
        let next = pool.character_id(4, 0);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(4, 5);
        run.set_offer(0, Some(current));
        run.set_coins(6);
        assert_eq!(run.roll_shop_cost(99), 3);
        assert_eq!(run.buy_shop_xp(), Ok((5, 3)));
        assert_eq!(run.coins(), 2);
        assert_eq!(run.offers(), &[Some(current)]);
        run.refresh_shop(|bound| bound - 1);
        assert_eq!(run.offers(), &[Some(next)]);
    }

    #[test]
    fn xp_prices_change_only_the_current_payment() {
        let mut run = crate::tests::state();
        run.set_shop_progress(5, 0);
        run.set_coins(3);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(
            (run.coins(), run.shop_level(), run.shop_experience()),
            (3, 5, 0)
        );
        assert_eq!(run.buy_shop_xp_at(2), Ok((5, 4)));
        assert_eq!(run.buy_shop_xp_at(0), Ok((5, 8)));
        assert_eq!(run.coins(), 1);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(run.shop_experience(), 8);
    }

    #[test]
    fn xp_crosses_multiple_levels_and_stops_at_the_normal_cap() {
        let mut run = crate::tests::state();
        assert_eq!(run.add_shop_xp(0), (1, 0));
        assert_eq!(run.add_shop_xp(15), (5, 1));
        assert_eq!(run.add_shop_xp(19), (6, 0));
        assert_eq!(run.add_shop_xp(40 + 52 + 72), (9, 0));
        assert_eq!(run.add_shop_xp(83), (9, 83));
        run.set_coins(10);
        assert_eq!(run.buy_shop_xp(), Ok((10, 0)));
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.coins(), 6);
        run.set_shop_progress(11, 0);
        assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.add_shop_xp(u32::MAX), (11, 0));
    }

    #[test]
    fn s2_difficulty_stages_round_trip_and_preserve_boundary() -> Result<(), &'static str> {
        use crate::{Difficulty, DifficultyStage};
        let mut run = crate::tests::state();
        assert_eq!(run.difficulty_stage().id(), Some(20601));
        for (level, count) in (0..=8).zip([3, 3, 3, 5, 7, 10, 10, 10, 20]) {
            let difficulty = Difficulty::try_from(level)?;
            assert_eq!(difficulty.configured_stage_count(), count);
            assert!(difficulty.stage(0).is_none());
            assert_eq!(
                difficulty.stage(count + 1).is_some(),
                difficulty == Difficulty::A8
            );
            for progress in 1..=count {
                let stage = difficulty.stage(progress).ok_or("missing stage")?;
                let id = 20100 + u32::from(level) * 100 + progress;
                assert_eq!(stage.id(), Some(id));
                assert_eq!(
                    stage.enemy_difficulty(),
                    u64::from(difficulty.stages()[(progress - 1) as usize].1)
                );
                assert_eq!(DifficultyStage::try_from(id)?, stage);
                assert!(run.set_difficulty_stage(stage));
                assert_eq!(run.difficulty_stage(), stage);
                assert_eq!(
                    run.difficulty().xp_to_next(5),
                    Some(if level < 5 { 16 } else { 20 })
                );
            }
        }
        for id in [10601, 20508, 20600, 20921] {
            assert!(DifficultyStage::try_from(id).is_err());
        }
        run.set_shop_progress(5, 16);
        assert!(!run.set_difficulty_stage(DifficultyStage::try_from(20507)?));
        assert_eq!(run.difficulty_stage().id(), Some(20920));
        Ok(())
    }

    #[test]
    fn a8_enemy_difficulty_extends_each_ten_stages() -> Result<(), &'static str> {
        use crate::Difficulty;
        for (progress, level) in [
            (1, 67),
            (10, 76),
            (11, 80),
            (20, 89),
            (21, 93),
            (30, 102),
            (31, 106),
            (101, 197),
            (u32::MAX, 5583457548),
        ] {
            let stage = Difficulty::A8.stage(progress).ok_or("missing A8 stage")?;
            assert_eq!(stage.enemy_difficulty(), level);
            assert_eq!(stage.id().is_some(), progress <= 20);
        }
        for (difficulty, level) in [
            (Difficulty::A5, 48),
            (Difficulty::A6, 58),
            (Difficulty::A7, 72),
        ] {
            assert_eq!(
                difficulty
                    .stage(10)
                    .ok_or("missing final stage")?
                    .enemy_difficulty(),
                level
            );
            assert!(difficulty.stage(11).is_none());
        }
        Ok(())
    }

    #[test]
    fn difficulty_changes_xp_from_a5_without_changing_draw_odds() {
        assert!(crate::Difficulty::try_from(9).is_err());
        assert!(crate::Difficulty::try_from(10).is_err());
        let mut run = crate::tests::state();
        use crate::Difficulty as D;
        for (level, difficulty) in (0..=8).zip([
            D::A0,
            D::A1,
            D::A2,
            D::A3,
            D::A4,
            D::A5,
            D::A6,
            D::A7,
            D::A8,
        ]) {
            assert_eq!(D::try_from(level), Ok(difficulty));
            run.set_shop_progress(5, 0);
            assert!(run.set_difficulty(difficulty));
            let expected = if level < 5 {
                [4, 6, 16, 36, 48, 60, 72]
            } else {
                [4, 6, 20, 40, 52, 72, 84]
            };
            assert_eq!(
                [3, 4, 5, 6, 7, 8, 9].map(|l| difficulty.xp_to_next(l)),
                expected.map(Some)
            );
            for invalid in [0, 10, 11, 255] {
                assert_eq!(difficulty.xp_to_next(invalid), None);
            }
            assert_eq!(run.shop_cost_odds(), &[45, 33, 20, 2, 0]);
            run.add_shop_xp(12);
            assert_eq!(
                run.buy_shop_xp_at(0),
                Ok(if level < 5 { (6, 0) } else { (5, 16) })
            );
        }
        assert!(!run.set_difficulty(D::A4));
        assert_eq!(run.shop_experience(), 16);
        assert_eq!(run.difficulty(), D::A8);
    }

    #[test]
    fn every_level_allocates_exactly_its_percentages() {
        let mut run = crate::tests::state();
        assert_eq!(run.shop_level(), 1);
        for level in 1..=11 {
            run.set_shop_progress(level, 0);
            let mut counts = [0; 5];
            for roll in 0..100 {
                counts[usize::from(run.roll_shop_cost(roll) - 1)] += 1;
            }
            assert_eq!(&counts, run.shop_cost_odds());
        }
        run.set_shop_progress(7, 0);
        assert_eq!(
            [0, 18, 19, 48, 49, 88, 89, 98, 99].map(|r| run.roll_shop_cost(r)),
            [1, 1, 2, 2, 3, 3, 4, 4, 5]
        );
    }

    #[test]
    fn partial_pool_preserves_relative_odds() {
        let mut three_cost = 0;
        let pool = crate::CardPool::new(crate::tests::catalog([0, 0, 1, 1, 0], 3));
        let three = pool.character_id(3, 0);
        let four = pool.character_id(4, 0);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(7, 0);
        for roll in 0..50 {
            run.refresh_shop(|bound| match bound {
                50 => roll,
                18 | 10 => 0,
                _ => panic!("unexpected draw range"),
            });
            if run.offers()[0] == Some(three) {
                three_cost += 1;
            } else {
                assert_eq!(run.offers()[0], Some(four));
            }
        }
        assert_eq!(three_cost, 40);
    }

    #[test]
    fn refresh_draws_cost_then_one_remaining_copy() {
        let mut pool = crate::CardPool::new(crate::tests::catalog([2, 1, 1, 1, 1], 3));
        let ids = [(1, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)]
            .map(|(cost, i)| pool.character_id(cost, i));
        // 将库存缩到可在一次刷新内依次抽尽各档。
        for (index, held) in [28, 29, 24, 17, 9, 8].into_iter().enumerate() {
            pool.reserve(ids[index], held);
        }
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 7,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(10, 0);
        let mut draws = [
            (100, 0),
            (3, 2),
            (100, 5),
            (1, 0),
            (90, 5),
            (1, 0),
            (70, 5),
            (1, 0),
            (30, 5),
            (1, 0),
            (5, 4),
            (2, 1),
            (5, 0),
            (1, 0),
        ]
        .into_iter();
        run.set_offer(5, Some(ids[1]));
        run.refresh_shop(|bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        });
        assert!(draws.next().is_none());
        assert_eq!(
            run.offers(),
            &[
                Some(ids[1]),
                Some(ids[2]),
                Some(ids[3]),
                Some(ids[4]),
                Some(ids[5]),
                Some(ids[0]),
                Some(ids[0])
            ]
        );
        assert_eq!(run.card_pool().unwrap().remaining(ids[0]), 0);
    }

    #[test]
    fn ordinary_purchase_is_atomic() {
        let mut run = crate::tests::state();
        let held = Unit {
            character: fixture_character(2),
            stars: 1,
        };
        let first = run.insert_unit(held);
        run.set_position(Position::Bench(0), Some(first)).unwrap();
        let card = run.catalog().character_id(2, 0);
        run.set_offer(0, Some(held.character));
        run.set_offer(1, Some(card));
        run.set_coins(1);

        assert_eq!(
            run.buy_shop_offer(run.offers().len()),
            Err(PurchaseError::EmptyOffer)
        );
        assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(
            run.bench(),
            &[Some(crate::BenchOccupant::Unit(first)), None]
        );
        assert_eq!(run.unit_slots(), &[Some(held)]);

        run.set_coins(2);
        let bought = run.buy_shop_offer(1).unwrap();
        assert_eq!(
            run.unit(bought),
            &Unit {
                character: card,
                stars: 1,
            }
        );
        assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::EmptyOffer));
        run.set_coins(1);
        assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(held.character), None, None]);
        assert_eq!(
            run.bench(),
            &[
                Some(crate::BenchOccupant::Unit(first)),
                Some(crate::BenchOccupant::Unit(bought))
            ]
        );
        assert_eq!(
            run.unit_slots(),
            &[
                Some(held),
                Some(Unit {
                    character: card,
                    stars: 1,
                })
            ]
        );
    }

    #[test]
    fn clearing_offer_keeps_neighboring_positions() {
        let mut run = crate::tests::state();
        assert_eq!(run.offers(), &[None; 3]);
        for (index, id) in [4, 4, 8].into_iter().enumerate() {
            run.set_offer(index, Some(fixture_character(id)));
        }
        run.set_offer(1, None);
        assert_eq!(
            run.offers(),
            &[Some(fixture_character(4)), None, Some(fixture_character(8))]
        );
    }

    #[test]
    fn full_bench_can_buy_two_cards_in_one_click() {
        let mut run = crate::tests::state();
        let target = run.catalog().character_id(2, 0);
        let survivor = run.insert_unit(Unit {
            character: target,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(survivor))
            .unwrap();
        for slot in 0..2 {
            let filler = run.insert_unit(Unit {
                character: fixture_character(4),
                stars: 1,
            });
            run.set_position(Position::Bench(slot), Some(filler))
                .unwrap();
        }
        for index in 0..3 {
            run.set_offer(index, Some(target));
        }
        run.set_coins(3);
        assert_eq!(run.buy_shop_offer(2), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.coins(), 3);
        assert_eq!(run.offers(), &[Some(target); 3]);
        assert_eq!(run.unit(survivor).stars, 1);
        run.set_coins(4);
        let promoted = run.buy_shop_offer(2).unwrap();
        assert_eq!(
            run.unit(promoted),
            &Unit {
                character: target,
                stars: 2,
            }
        );
        assert_eq!(run.field(), &[Some(promoted)]);
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers()[2], None);
        assert_eq!(run.offers().iter().flatten().count(), 1);
    }

    #[test]
    fn full_bench_buys_one_and_merges_equipment_across_advanced_items() {
        use crate::EquipmentLocation;
        let mut run = crate::tests::state().with_equipment_catalog(
            crate::EquipmentCatalog::new([(1, 2, 12)], Default::default(), Default::default())
                .into(),
        );
        let character = run.catalog().character_id(3, 0);
        let copy = Unit {
            character,
            stars: 1,
        };
        let bench = run.insert_unit(copy);
        let field = run.insert_unit(copy);
        let filler = run.insert_unit(Unit {
            character,
            stars: 2,
        });
        run.set_position(Position::Field(0), Some(field)).unwrap();
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        run.set_position(Position::Bench(1), Some(filler)).unwrap();
        // 装备的插入顺序故意与位置顺序相反。
        let [bag_right, bag_left, _, field_right, field_middle, product] = [
            (60, bench, 2),
            (50, bench, 1),
            (2, bench, 0),
            (30, field, 2),
            (20, field, 1),
            (1, field, 0),
        ]
        .map(|(definition, unit, slot)| {
            crate::tests::place_equipment(
                &mut run,
                definition,
                EquipmentLocation::Equipped { unit, slot },
            )
        });
        run.set_offer(0, Some(character));
        run.set_offer(2, Some(character));
        run.set_coins(3);
        let keep = run.buy_shop_offer(2).unwrap();
        assert_eq!(keep, field);
        assert_eq!(run.unit(keep).stars, 2);
        assert_eq!(run.field(), &[Some(field)]);
        assert_eq!(
            run.bench(),
            &[None, Some(crate::BenchOccupant::Unit(filler))]
        );
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(character), None, None]);
        let gear = run.equipment();
        assert_eq!(gear.len(), 5);
        for (id, definition, location) in [
            (
                product,
                12,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 0,
                },
            ),
            (
                field_middle,
                20,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 1,
                },
            ),
            (
                field_right,
                30,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 2,
                },
            ),
            (bag_left, 50, EquipmentLocation::Bag),
            (bag_right, 60, EquipmentLocation::Bag),
        ] {
            let item = gear.iter().find(|e| e.instance_id == id).unwrap();
            assert_eq!((item.definition_id, item.location), (definition, location));
        }
    }

    #[test]
    fn bench_only_purchase_uses_leftmost_result_and_minimum_cards() {
        let character = fixture_character(3);
        let unit = Unit {
            character,
            stars: 1,
        };
        for full in [false, true] {
            let mut run = RunState::empty(
                crate::Layout {
                    offers: 2,
                    field: 0,
                    bench: 3,
                },
                crate::tests::fixtures(),
            );
            let right = run.insert_unit(unit);
            let middle = run.insert_unit(unit);
            run.set_position(Position::Bench(2), Some(right)).unwrap();
            run.set_position(Position::Bench(1), Some(middle)).unwrap();
            if full {
                let other = run.insert_unit(Unit {
                    character: fixture_character(9),
                    stars: 1,
                });
                run.set_position(Position::Bench(0), Some(other)).unwrap();
            }
            run.set_offer(0, Some(character));
            run.set_offer(1, Some(character));
            run.set_coins(1);
            let keep = run.buy_shop_offer(1).unwrap();
            assert_eq!(
                run.bench()[usize::from(full)],
                Some(crate::BenchOccupant::Unit(keep))
            );
            assert_eq!(run.unit(keep).stars, 2);
            assert_eq!(
                run.units()
                    .filter(|(_, u)| u.character == character)
                    .count(),
                1
            );
            assert_eq!(run.offers(), &[Some(character), None]);
        }
    }

    #[test]
    fn overflow_equipment_from_first_merge_cannot_combine_in_second_merge() {
        use crate::{EquipmentCatalog, EquipmentLocation, Layout};
        let mut run = RunState::empty(
            Layout {
                offers: 3,
                field: 1,
                bench: 3,
            },
            crate::tests::fixtures(),
        )
        .with_equipment_catalog(
            EquipmentCatalog::new([(10, 20, 30)], Default::default(), Default::default()).into(),
        );
        let character = fixture_character(0);
        for (pos, stars, items) in [
            (Position::Field(0), 2, &[10][..]),
            (Position::Bench(0), 1, &[40, 50, 60]),
            (Position::Bench(1), 1, &[20]),
            (Position::Bench(2), 2, &[]),
        ] {
            let unit = run.insert_unit(Unit { character, stars });
            run.set_position(pos, Some(unit)).unwrap();
            for (slot, &definition) in items.iter().enumerate() {
                crate::tests::place_equipment(
                    &mut run,
                    definition,
                    EquipmentLocation::Equipped { unit, slot },
                );
            }
        }
        run.set_offer(0, Some(character));
        run.set_coins(1);
        let keep = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(keep).stars, 3);
        let mut equipped = [0; 3];
        let mut bag = vec![];
        for item in run.equipment() {
            match item.location {
                EquipmentLocation::Equipped { unit, slot } => {
                    assert_eq!(unit, keep);
                    equipped[slot] = item.definition_id;
                }
                EquipmentLocation::Implant { .. } => unreachable!(),
                EquipmentLocation::Bag => bag.push(item.definition_id),
            }
        }
        assert_eq!(equipped, [10, 40, 50]);
        bag.sort_unstable();
        assert_eq!(bag, [20, 60]);
    }

    #[test]
    fn purchase_chains_to_three_stars_with_equipment_in_position_order() {
        use crate::{Equipment, EquipmentLocation, Layout};
        // 有空格买一张、满席买一张、满席补买两张均走同一段二星升三星逻辑。
        for (bench_size, singles, cost) in [(3, 2, 1), (2, 2, 1), (1, 1, 2)] {
            let run = RunState::empty(
                Layout {
                    offers: 3,
                    field: 2,
                    bench: bench_size + 1,
                },
                crate::tests::fixtures(),
            );
            let mut run = run.with_equipment_catalog(
                crate::EquipmentCatalog::new(
                    [(10, 20, 30)],
                    Default::default(),
                    Default::default(),
                )
                .into(),
            );
            let character = fixture_character(5);
            let double = Unit {
                character,
                stars: 2,
            };
            let front = run.insert_unit(double);
            let back = run.insert_unit(double);
            run.set_position(Position::Field(0), Some(front)).unwrap();
            run.set_position(Position::Bench(bench_size), Some(back))
                .unwrap();
            for (unit, definition) in [(front, 10), (back, 90)] {
                crate::tests::place_equipment(
                    &mut run,
                    definition,
                    EquipmentLocation::Equipped { unit, slot: 0 },
                );
            }
            for slot in 0..singles {
                let id = run.insert_unit(Unit {
                    character,
                    stars: 1,
                });
                run.set_position(Position::Bench(slot), Some(id)).unwrap();
                if slot == singles - 1 {
                    crate::tests::place_equipment(
                        &mut run,
                        20,
                        EquipmentLocation::Equipped { unit: id, slot: 0 },
                    );
                }
            }
            for index in 0..3 {
                run.set_offer(index, Some(character));
            }
            run.set_coins(5);
            let result = run.buy_shop_offer(2).unwrap();
            assert_eq!(result, front);
            assert_eq!(run.unit(result).stars, 3);
            assert_eq!(run.units().count(), 1);
            assert_eq!(run.field(), &[Some(front), None]);
            assert!(run.bench().iter().all(Option::is_none));
            assert_eq!(run.coins(), 5 - cost);
            assert_eq!(run.offers().iter().flatten().count(), 3 - cost as usize);
            assert_eq!(
                run.equipment(),
                &[
                    Equipment {
                        instance_id: 1,
                        definition_id: 30,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 0
                        }
                    },
                    Equipment {
                        instance_id: 2,
                        definition_id: 90,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 1
                        }
                    },
                ]
            );
        }
    }

    #[test]
    fn character_data_controls_the_last_promotion() {
        for cap in [3, 4] {
            let defs = crate::tests::catalog([1, 0, 0, 0, 0], cap);
            let character = defs.character_id(1, 0);
            let mut run = RunState::empty(
                crate::Layout {
                    offers: 1,
                    field: 1,
                    bench: 6,
                },
                defs,
            );
            for (slot, stars) in [3, 3, 2, 2, 1, 1].into_iter().enumerate() {
                let id = run.insert_unit(Unit { character, stars });
                let pos = if slot == 0 {
                    Position::Field(0)
                } else {
                    Position::Bench(slot - 1)
                };
                run.set_position(pos, Some(id)).unwrap();
            }
            run.set_offer(0, Some(character));
            run.set_coins(1);
            let id = run.buy_shop_offer(0).unwrap();
            assert_eq!(
                (
                    run.unit(id).stars,
                    run.catalog().get(run.unit(id).character).max_stars
                ),
                (cap, cap)
            );
            assert_eq!(run.units().count(), if cap == 4 { 1 } else { 3 });
        }
    }
}
