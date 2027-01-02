//! 逐步校验对决策和战斗有影响的局面。只在记录或回放时采集。
use super::{AhaNumber, CrystalNumber, ItemNumber, UnitNumber};
use crate::{
    Position,
    board::BenchOccupant,
    effect::MemberTarget,
    items::EquipmentLocation,
    route::{NodeFury, NodeId, session::MatchSession},
    shop::{AhaProduct, ShopOffer},
};
use serde::{Deserialize, Serialize};

/// 轨迹每次成功提交后的核对数据。配合 [`super::Event`] 中的候选、货架和余额定位首次分歧。策略读取 [`crate::simulation::Observation`]。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// 当前小队生命点数。
    pub health: u32,
    /// 本次操作后的生命上限。
    pub max_health: u32,
    /// 下一次自动发牌是否保留原货架。
    pub shop_locked: bool,
    /// 因供不应求显示「卖掉了」的原始零基货位。
    pub sold_out: Vec<usize>,
    /// 已绑定开拓商店时的货架、开拓力和累计消费。
    pub train_shop: Option<TrainShopState>,
    /// 千星商会的有效档位、特权卡充能与当前宝库。
    pub chamber: crate::traits::Chamber,
    /// 当前可见的翡翠黑市，含已售出的轮换空位。
    pub jade: Option<crate::traits::JadeMarket>,
    /// 各类投影仪和对应的剩余使用次数。
    pub projectors: [(crate::items::ProjectorKind, u32); crate::items::ProjectorKind::ALL.len()],
    /// 普通冶金炉的可用次数。
    pub furnace_uses: u32,
    /// 尚未消耗的好运令牌数。
    pub lucky_tokens: u32,
    /// 普通拆装扳手剩余次数，精密扳手另列在道具中。
    pub wrench_uses: u32,
    /// 原始货位上角色商品的当前应付金币，其他货位为 `None`。
    pub shop_prices: Vec<Option<u32>>,
    /// 本局幻月游戏分支和当前进度。
    pub moon_game: Option<crate::traits::MoonGame>,
    /// 已揭晓的剧本、菜单及其发放进度。
    pub trait_equipment: Option<crate::items::TraitEquipment>,
    /// 融资危机剩余手刷次数，零表示已解除涨价，词缀未生效时为 `None`。
    pub financing_refreshes_left: Option<u8>,
    /// 本位面的变宝为废是否还可触发。
    pub craft_waste_pending: bool,
    /// 本次操作后生效的奇遇伙伴效果编号。
    pub companion_effect: u32,
    /// 人才黑洞标记的零基商店货位。
    pub black_hole_slot: Option<usize>,
    /// 黑洞乱流标记的零基备战席位置。
    pub turbulent_bench: Option<usize>,
    /// 坍缩奇点的实例编号和增幅，含暂未上场的装备。
    pub singularity: Option<crate::companion::Singularity>,
    /// 特殊单位的配置编号、实际场格及三个装备位的定义编号。
    pub npcs: Vec<(u32, usize, [Option<u32>; 3])>,
    /// 已选茶歇事件对应的伙伴效果编号。
    pub chosen_tea_event: Option<u32>,
    /// 当前是否标记了泡泡狼的扑满骇入。
    pub hacked_trotter: bool,
    /// 菇菇兔本轮模仿的伙伴效果编号。
    pub tea_mimic: Option<u32>,
    /// 本位面首次刷新投资的升档机会是否仍在。
    pub investment_refresh_upgrade: bool,
    /// 不死狼当前委托及达标进度。
    pub contract: Option<crate::companion::Contract>,
    /// 当前节点等待领取的茶歇选项，无茶歇时为空。
    pub tea: Vec<crate::companion::TeaOption>,
    /// 当前实际节点的狂化或弱化标记。
    pub fury: NodeFury,
    /// 按路线顺序记录的本位面节点编号与特殊标记。
    pub plane_fury: Vec<(NodeId, NodeFury)>,
    /// 商店当前等级。
    pub level: u8,
    /// 当前等级内保留的商店经验。
    pub experience: u32,
    /// 常驻与位面普通免费手刷的剩余次数之和。
    pub free_refreshes: u32,
    /// 菇菇兔强制刷新轮数与剩余等待时间。
    pub market: Option<crate::companion::MarketTimer>,
    /// 第五格当前的阿哈商品或神迹。
    pub aha_offer: Option<SpecialOffer>,
    /// 按场格、备战席和溢出区顺序保存的角色实例。
    pub units: Vec<PlacedUnit>,
    /// 备战席和溢出区中的箱子位置及类别。
    pub boxes: Vec<(Position, crate::items::EquipmentBoxKind)>,
    /// 当前持有的投资定义编号。
    pub investments: Vec<u32>,
    /// 按选取次序保存的银狼 LV.999 控制台改件。
    pub silver_wolf_console: Vec<u32>,
    /// 史瓦罗已确认的改装编号，保留重复升级。
    pub svarog: Vec<u32>,
    /// 仍占用光环位的记录，含暂时停用的来源。
    pub spotlights: Vec<OwnedSpotlight>,
    /// 当前仍生效的敌人词缀编号，缺省时记为空列表。
    pub affixes: Vec<u32>,
    /// 待开晶矿的实例编号和品质，按库存顺序记录。
    pub crystals: Vec<(CrystalNumber, crate::items::CrystalQuality)>,
    /// 独立道具的实例编号与种类，按库存顺序记录。
    pub items: Vec<(ItemNumber, crate::items::Consumable)>,
    /// 普通装备的实例编号、定义编号与当前位置。
    pub equipment: Vec<(u32, u32, Location)>,
    /// 专属部品栏中每件阿哈装备的实例编号和定义编号。
    pub aha_bag: Vec<(AhaNumber, u32)>,
    /// 生效的阿哈装备栏，按槽位保留空位或实例与定义编号。
    pub aha_slots: Vec<Option<(AhaNumber, u32)>>,
}

/// 供回放核对的开拓商店状态，余额与价格均以开拓力计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainShopState {
    /// 当前可消费的开拓力。
    pub power: u32,
    /// 本局计入列车成长的开拓力累计消费。
    pub spent: u32,
    /// 当前生效的列车配置编号。
    pub engine: Option<u32>,
    /// 距帕姆王解锁还需累计消费的开拓力，未配置时为 `None`。
    pub pam_remaining: Option<u32>,
    /// 下次购买开拓改件的价格，独立定价的固定货架为 `None`。
    pub attachment_price: Option<u32>,
    /// 光轨、燃料和加速共用的下一次价格，无可售商品时为 `None`。
    pub enhancement_price: Option<u32>,
    /// 当前是否已经开店。
    pub open: bool,
    /// 可见商品的目录下标与本次售价，按货架顺序排列。
    pub shelf: Vec<(usize, u32)>,
}

/// 一个仍持有的光环及其本局进度。持有期间效果可能因目标或覆盖关系暂停。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedSpotlight {
    /// 光环的图鉴编号。
    pub id: u32,
    /// 当前绑定角色的战斗形态编号，未绑定具体角色时为 `None`。
    pub role: Option<u32>,
    /// 当前持续效果来源的启停或覆盖状态。
    pub status: crate::effect::EffectStatus,
    /// 该光环按自身规则记录的计数或剩余进度。
    pub progress: u8,
    /// 进阶刷新积累的层数。
    pub refresh_stacks: u16,
}

/// 在场格或备战区实际占有位置的角色记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedUnit {
    /// 该角色牌在轨迹中的实例序号。
    pub number: UnitNumber,
    /// 记录本步后角色所在的实际位置。
    pub position: Position,
    /// 按当前费用解析的战斗角色编号，未绑定赛季形态时为 `None`。
    pub role: Option<u32>,
    /// 运营卡牌当前星级，战斗临时提拔另计。
    pub stars: u8,
}

/// 普通装备在诊断记录中的位置，穿戴者使用轨迹内的角色序号。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    /// 位于普通部品栏中。
    Bag,
    /// 位于指定角色的独立改件位。
    Implant(UnitNumber),
    /// 位于指定角色的常规装备槽，第二项是零基槽位。
    Equipped(UnitNumber, usize),
}

/// 普通货架第五格出现的阿哈商品，保留定义编号供回放核对。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialOffer {
    /// 上架时确定的神迹形态编号。
    Miracle(u16),
    /// 阿哈简易装备的定义编号。
    Basic(u32),
    /// 阿哈进阶装备的定义编号。
    Advanced(u32),
    /// 阿哈简易装备箱。
    BasicBox,
    /// 阿哈专用拆装扳手。
    RemovalWrench,
    /// 阿哈专用冶金炉。
    Furnace,
    /// 阿哈专用特权卡。
    PrivilegeCard,
}

impl From<AhaProduct> for SpecialOffer {
    fn from(product: AhaProduct) -> Self {
        match product {
            AhaProduct::Miracle(m) => Self::Miracle(m.id()),
            AhaProduct::Basic(id) => Self::Basic(id),
            AhaProduct::Advanced(id) => Self::Advanced(id),
            AhaProduct::BasicBox => Self::BasicBox,
            AhaProduct::RemovalWrench => Self::RemovalWrench,
            AhaProduct::Furnace => Self::Furnace,
            AhaProduct::PrivilegeCard => Self::PrivilegeCard,
        }
    }
}

impl Snapshot {
    pub(super) fn capture(game: &MatchSession) -> Self {
        let run = game.run();
        let mut units = Vec::new();
        let mut boxes = Vec::new();
        let mut place = |id, position| {
            let unit = run.unit(id);
            units.push(PlacedUnit {
                number: UnitNumber(id.number()),
                position,
                role: run.battle_role(unit.character),
                stars: unit.stars,
            });
        };
        for (i, &slot) in run.board.field().iter().enumerate() {
            if let Some(id) = slot {
                place(id, Position::Field(i));
            }
        }
        for (position, slot) in run.board.reserve_slots() {
            match slot {
                Some(BenchOccupant::Unit(id)) => place(id, position),
                Some(BenchOccupant::Box(b)) => boxes.push((position, b.kind)),
                None => {}
            }
        }
        let aha =
            |e: &crate::items::AhaEquipment| (AhaNumber(e.instance_id.number()), e.definition_id);
        Self {
            health: run.health().current,
            max_health: run.health().maximum,
            shop_locked: run.shop.locked(),
            chamber: run.chamber(),
            jade: run.jade_market().copied(),
            projectors: run.items.projectors(),
            furnace_uses: run.items.furnace_uses(),
            lucky_tokens: run.items.lucky_tokens(),
            wrench_uses: run.items.removal_wrench_uses(),
            shop_prices: (0..run.shop.offers().len())
                .map(|i| run.shop_unit_price(i))
                .collect(),
            moon_game: run.moon_game(),
            trait_equipment: run.trait_equipment(),
            train_shop: run.traits.trailblaze_shop().map(|s| TrainShopState {
                power: s.power(),
                spent: s.spent(),
                engine: s.train().map(|t| t.id),
                pam_remaining: s.pam_remaining(),
                attachment_price: s.attachment_price(),
                enhancement_price: s.enhancement_price(),
                open: s.is_open(),
                shelf: s.offers().map(|(i, offer)| (i, offer.price)).collect(),
            }),
            sold_out: (0..run.shop.offers().len())
                .filter(|&i| run.shop.offer(i) == Some(ShopOffer::SoldOut))
                .collect(),
            financing_refreshes_left: run.financing_refreshes_left(),
            craft_waste_pending: run.craft_waste_pending(),
            companion_effect: run.companion.effect(),
            hacked_trotter: run.companion.hacked_trotter,
            chosen_tea_event: run.companion.chosen_tea_event().map(|e| e.0),
            black_hole_slot: run.companion.black_hole_slot(),
            turbulent_bench: run.companion.turbulent_bench(),
            singularity: run.singularity(),
            npcs: run
                .board
                .npcs()
                .iter()
                .map(|npc| (npc.npc_id, npc.field, npc.equipment))
                .collect(),
            investment_refresh_upgrade: run.companion.investment_refresh_upgrade(),
            tea_mimic: run.companion.tea_mimic().map(|v| v.0),
            contract: run.companion.contract(),
            tea: if game.route().tea_due() {
                run.tea_options()
            } else {
                Vec::new()
            },
            fury: game.route().current().fury,
            plane_fury: game.route().plane_fury().collect(),
            level: run.economy.level(),
            experience: run.economy.experience(),
            free_refreshes: run.free_shop_refreshes(),
            market: run.companion.market_refreshes(),
            aha_offer: (0..run.shop.offers().len()).find_map(|i| match run.shop.offer(i)? {
                ShopOffer::Aha(product) => Some(product.into()),
                ShopOffer::Character(_) | ShopOffer::SoldOut => None,
            }),
            units,
            boxes,
            investments: run.investments().iter().map(|i| i.id()).collect(),
            silver_wolf_console: run.traits.silver_wolf_console().to_vec(),
            svarog: run.traits.svarog_progress().enhancements.clone(),
            spotlights: run
                .spotlights
                .owned()
                .map(|r| OwnedSpotlight {
                    id: r.selected.id,
                    role: match r.target {
                        MemberTarget::Character(id) => run.battle_role(id),
                        _ => None,
                    },
                    status: run
                        .effects
                        .status(r.handle)
                        .expect("owned spotlight has an effect"),
                    progress: r.progress,
                    refresh_stacks: r.refresh_stacks,
                })
                .collect(),
            affixes: run.enemy_affixes().unwrap_or_default().to_vec(),
            crystals: run
                .crystals
                .pending()
                .map(|(id, q)| (CrystalNumber(id.number()), q))
                .collect(),
            items: run
                .items
                .consumables()
                .iter()
                .map(|i| (ItemNumber(i.id.number()), i.kind))
                .collect(),
            equipment: run
                .items
                .equipment()
                .iter()
                .map(|e| {
                    (
                        e.instance_id,
                        e.definition_id,
                        match e.location {
                            EquipmentLocation::Bag => Location::Bag,
                            EquipmentLocation::Implant { unit } => {
                                Location::Implant(UnitNumber(unit.number()))
                            }
                            EquipmentLocation::Equipped { unit, slot } => {
                                Location::Equipped(UnitNumber(unit.number()), slot)
                            }
                        },
                    )
                })
                .collect(),
            aha_bag: run.items.aha_bag().iter().map(aha).collect(),
            aha_slots: run
                .traits
                .aha_slots()
                .iter()
                .map(|slot| slot.as_ref().map(aha))
                .collect(),
        }
    }
}
