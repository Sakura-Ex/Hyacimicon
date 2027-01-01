//! 同一组指令用于手动决策和整局模拟。实际执行复用运营状态的交易与穿戴规则。
use super::{ActionError as E, ActionResult as R, DecisionSession, MatchSession, menus::Menu};
use crate::{
    Position, RunState, UnitId,
    effect::Draw,
    items::{AhaEquipmentId, ConsumableId, ProjectorKind, ReforgeTarget},
    traits::{JadeSku, TraitId},
};

/// 普通货架、阿哈商品、列车商店和翡翠黑市。购买下标以当前货架为准。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ShopAction {
    Buy(usize),
    BuyXp,
    #[cfg_attr(feature = "diagnostics", serde(rename = "RefreshShop"))]
    Refresh,
    #[cfg_attr(feature = "diagnostics", serde(rename = "LockShop"))]
    Lock(bool),
    BuyAha,
    /// 本节点首次开店时揭示货位。
    OpenTrailblaze,
    BuyTrailblaze(usize),
    CloseTrailblaze,
    /// 购买当前黑市的一组招牌或轮换商品。
    BuyJade(JadeSku),
    /// 解锁三星黑市后免费重抽轮换商品。
    RefreshJade,
}

/// 阵容调整和角色选择。暂停战斗或临时返回备战时只能在允许的区域换位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum LineupAction<U = UnitId, T = TraitId> {
    Swap(Position, Position),
    Sell(U),
    /// 将一张符合条件的卡转化为场上白厄的永久薪火。
    SacrificeToPhainon {
        owner: U,
        source: U,
    },
    /// 为梦境交织指定两位场上舞伴。
    ChooseDancePartners {
        first: U,
        second: U,
    },
    /// 任命一名前台角色为巡海游侠。
    ChooseRanger {
        target: U,
    },
    ChooseImbibitorTrait(T),
    /// 为持有从师的场上角色指定另一名场上角色为师父。
    ChooseMentor {
        student: U,
        mentor: U,
    },
}

/// 使用角色装备、消耗品、箱典和聘用书。实例编号在本局内有效。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum GearAction<U = UnitId, I = ConsumableId> {
    /// 出售指定实例的部品栏装备。
    SellEquipment(u32),
    /// 使用部品栏中两件装备的实例编号合成。
    CombineInBag(u32, u32),
    Equip {
        instance: u32,
        unit: U,
    },
    /// 在正常备战阶段对指定角色使用一枚投影仪。
    UseProjector {
        kind: ProjectorKind,
        target: U,
    },
    /// 优先用精密扳手卸下指定角色的装备。
    UseWrench(U),
    /// 用普通冶金炉重铸部品栏装备或指定角色穿戴的装备。
    UseFurnace(ReforgeTarget<U>),
    /// 从该角色的推荐装备中抽取四件，使用 Choose 选一件放入部品栏。
    UseLuckyToken(U),
    /// 消耗指定普通特权卡升级装备，产物回到部品栏。
    UsePrivilege {
        card: I,
        instance: u32,
    },
    /// 揭晓箱典或聘用书的四个选项。重复查看沿用首次结果。
    ViewBox(Position),
    ChooseBox(Position, usize),
}

/// 阿哈专属栏的穿戴、卸下、升级和重铸。普通装备使用 [GearAction]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum AhaAction<A = AhaEquipmentId, I = ConsumableId, U = UnitId> {
    #[cfg_attr(feature = "diagnostics", serde(rename = "EquipAha"))]
    /// 将专属栏的一件装备穿给阿哈。
    Equip(A),
    #[cfg_attr(feature = "diagnostics", serde(rename = "EquipAhaOnCharacter"))]
    /// 将专属栏的一件装备穿给普通角色，需持有独乐乐不如众乐乐。
    EquipOnCharacter { instance: A, unit: U },
    #[cfg_attr(feature = "diagnostics", serde(rename = "UseAhaWrench"))]
    UseWrench(I),
    #[cfg_attr(feature = "diagnostics", serde(rename = "UseAhaPrivilege"))]
    UsePrivilege { card: I, target: A },
    #[cfg_attr(feature = "diagnostics", serde(rename = "ViewAhaFurnace"))]
    ViewFurnace { furnace: I, target: A },
    #[cfg_attr(feature = "diagnostics", serde(rename = "UseAhaFurnace"))]
    UseFurnace {
        furnace: I,
        target: A,
        choice: usize,
    },
}

impl ShopAction {
    pub(super) fn apply(self, run: &mut RunState, below: Draw<'_>) -> Result<(), E> {
        use ShopAction::*;
        match self {
            Buy(i) => {
                run.buy_with_companion(i, below).map_err(E::Purchase)?;
            }
            BuyXp => {
                run.buy_shop_xp().map_err(E::BuyXp)?;
            }
            Refresh => run.buy_shop_refresh(below).map_err(E::Purchase)?,
            Lock(locked) => run.set_shop_locked(locked),
            BuyAha => {
                run.buy_aha_offer(below).map_err(E::Purchase)?;
            }
            OpenTrailblaze => run
                .show_trailblaze_shop(below)
                .then_some(())
                .ok_or(E::CannotTradeTrailblaze)?,
            CloseTrailblaze => run
                .traits
                .close_trailblaze_shop()
                .then_some(())
                .ok_or(E::CannotTradeTrailblaze)?,
            BuyTrailblaze(i) => run
                .buy_trailblaze_offer_with(i, below)
                .then_some(())
                .ok_or(E::CannotTradeTrailblaze)?,
            BuyJade(sku) => run
                .buy_jade(sku, below)
                .then_some(())
                .ok_or(E::CannotTradeJade)?,
            RefreshJade => run
                .refresh_jade(below)
                .then_some(())
                .ok_or(E::CannotTradeJade)?,
        }
        Ok(())
    }
}

impl LineupAction {
    pub(super) fn apply(self, game: &mut MatchSession) -> Result<(), E> {
        use LineupAction::*;
        let run = &mut game.run;
        let accepted = match self {
            Swap(a, b) => return game.reposition(a, b).map_err(E::Position),
            Sell(unit) => {
                if !run.can_sell_unit(unit) {
                    return Err(E::InvalidUnit);
                }
                run.sell_unit(unit);
                return Ok(());
            }
            SacrificeToPhainon { owner, source } => {
                run.sacrifice_to_phainon(owner, source).is_some()
            }
            ChooseDancePartners { first, second } => {
                run.choose_trait_units(crate::traits::DANCE, [first, second])
            }
            ChooseRanger { target } => run.choose_trait_units(crate::traits::RANGER, [target]),
            ChooseImbibitorTrait(id) => run.choose_imbibitor_trait(id),
            ChooseMentor { student, mentor } => run.choose_mentor(student, mentor),
        };
        accepted.then_some(()).ok_or(E::InvalidChoice)
    }
}

impl GearAction {
    pub(super) fn apply(self, game: &mut DecisionSession, below: Draw<'_>) -> Result<R, E> {
        use GearAction::*;
        let run = &mut game.session.run;
        let (accepted, error) = match self {
            SellEquipment(instance) => (
                run.sell_equipment(instance).is_some(),
                E::CannotSellEquipment,
            ),
            CombineInBag(first, second) => (run.combine_in_bag(first, second), E::CannotCombine),
            Equip { instance, unit } => (run.equip_from_bag(instance, unit), E::CannotEquip),
            UseProjector { kind, target } => {
                (run.use_projector(kind, target), E::CannotUseProjector)
            }
            UseWrench(unit) => (run.use_wrench(unit), E::CannotUseWrench),
            UseFurnace(target) => (run.use_furnace(target, below), E::CannotUseFurnace),
            UsePrivilege { card, instance } => (
                run.use_privilege_card(card, instance),
                E::CannotUsePrivilege,
            ),
            UseLuckyToken(unit) => {
                let options = run
                    .lucky_token_options(unit, below)
                    .ok_or(E::CannotUseLuckyToken)?;
                game.menu = Some(Menu::LuckyToken { unit, options });
                return Ok(R::Applied);
            }
            ViewBox(pos) => {
                if let Some(options) = run.view_hiring(pos, &mut *below) {
                    return Ok(R::Hiring(options));
                }
                return run
                    .view_equipment_box(pos, below)
                    .map(R::Equipment)
                    .ok_or(E::CannotOpen);
            }
            ChooseBox(pos, choice) => (
                run.hire_character(pos, choice).is_some()
                    || run.open_equipment_box(pos, choice).is_some()
                    || run.open_aha_equipment_box(pos, choice).is_some(),
                E::InvalidChoice,
            ),
        };
        accepted.then_some(R::Applied).ok_or(error)
    }
}

impl AhaAction {
    pub(super) fn apply(self, run: &mut RunState, below: Draw<'_>) -> Result<R, E> {
        use AhaAction::*;
        let (accepted, error) = match self {
            Equip(id) => (run.equip_aha(id), E::CannotEquip),
            EquipOnCharacter { instance, unit } => {
                (run.equip_aha_on_character(instance, unit), E::CannotEquip)
            }
            UseWrench(id) => (run.use_aha_removal_wrench(id), E::CannotUseWrench),
            UsePrivilege { card, target } => (
                run.use_aha_privilege_card(card, target),
                E::CannotUseAhaPrivilege,
            ),
            ViewFurnace { furnace, target } => {
                return run
                    .view_aha_furnace(furnace, target, below)
                    .map(R::Equipment)
                    .ok_or(E::CannotUseFurnace);
            }
            UseFurnace {
                furnace,
                target,
                choice,
            } => (
                run.use_aha_furnace(furnace, target, choice),
                E::CannotUseFurnace,
            ),
        };
        accepted.then_some(R::Applied).ok_or(error)
    }
}
