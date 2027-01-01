use crate::{
    CharacterId, RunState, Unit, UnitId,
    board::{BenchOccupant, CharacterForm, FieldOccupant, Npc},
    environment::{EvolutionBoost, GrowthGain, ReserveBoost},
    items::{
        AhaEquipment, AhaEquipmentId, ConsumableId, ConsumableInstance, CrystalId, CrystalQuality,
        Equipment, EquipmentBoxKind,
    },
    spotlight::SpotlightImplant,
    traits::TraitId,
};

/// 局内角色定义。以 [CharacterId::index] 查询，保留阿哈当前的费用和游戏角色编号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// 当前战斗形态和实际费用，升费后沿用同一目录位置。
    pub form: CharacterForm,
    /// 角色目录给出的最高星级。
    pub max_stars: u8,
    /// 目录登记的固有羁绊，使用本局索引。
    pub innate: Box<[TraitId]>,
    /// 以角色定义为单位获得的额外羁绊，所有同名牌共享。
    pub extra: Vec<TraitId>,
}

/// 一张已持有的卡。具体位置由 [Board] 的各格记录。
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// 此张牌的实例编号。合成、献祭或出售后重新查看存活实例。
    pub id: UnitId,
    /// 此牌的角色定义和当前星级。
    pub unit: Unit,
    /// 按当前局面计算的出售金币，能否出售另见 [`Self::sellable`]。
    pub sale_price: u32,
    /// 当前角色规则是否允许出售这张牌，实际操作还要符合菜单限制。
    pub sellable: bool,
    /// 薪火转化表数值，当前可转化对象以操作表为准。
    pub phainon_flame: Option<u32>,
    /// 当前普通装备槽总数，独立改件另计。
    pub equipment_slots: usize,
    /// 共生战衣当前提供的三件套装效果。
    pub suit: Option<[Equipment; 3]>,
    /// 主角光环锁定的改件，随光环规则生效。
    pub locked_implant: Option<SpotlightImplant>,
    /// 从师当前有效的上阵师父实例，失效期间为 `None`。
    pub mentor: Option<UnitId>,
    /// 此实例闭关剩余的正式入场次数。
    pub retreat_remaining: Option<u8>,
    /// 该实例是否因终身雇佣被锁定在场上。
    pub retained: bool,
    /// 此实例已取得的永久成长增量，保留属性类型和原始百万分值。
    pub growth: Vec<GrowthGain>,
    /// 进化算法在该实例上已经累计的层数与加成。
    pub evolution: Option<EvolutionBoost>,
    /// 人才储备按该实例费用和当前星级提供的加成。
    pub reserve: Option<ReserveBoost>,
    /// 当前计入战斗的羁绊配置编号，含星徽和特殊羁绊规则。
    pub battle_traits: Vec<u32>,
}

/// 已查看的武装箱或聘用书，按四选一的顺序排列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxContents {
    /// 查看时抽出的四个装备定义编号。
    Equipment([u32; 4]),
    /// 聘用书中已经揭晓的四个角色定义。
    Hiring([CharacterId; 4]),
}

/// 备战席与溢出区的非空格。首次查看前，箱子只显示种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reserve {
    /// 此格中的角色实例，可在 [`Board::cards`] 中按编号查找。
    Unit(UnitId),
    /// 占用此格的箱典或聘用书。
    Box {
        /// 用于决定候选池和领取入口的箱子类别。
        kind: EquipmentBoxKind,
        /// 查看后冻结的四个选项，首次查看前为 `None`。
        contents: Option<BoxContents>,
    },
}

fn reserve(run: &RunState, slots: &[Option<BenchOccupant>]) -> Vec<Option<Reserve>> {
    slots
        .iter()
        .map(|slot| {
            slot.map(|value| match value {
                BenchOccupant::Unit(id) => Reserve::Unit(id),
                BenchOccupant::Box(item) => Reserve::Box {
                    kind: item.kind,
                    contents: item.revealed().map(|ids| match item.kind {
                        EquipmentBoxKind::Hiring(_) => {
                            BoxContents::Hiring(ids.map(|i| run.catalog().id_at(i as usize)))
                        }
                        _ => BoxContents::Equipment(ids),
                    }),
                },
            })
        })
        .collect()
}

/// 角色、前后台、特殊单位和备战席。所有位置下标与 [crate::Position] 一致。
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    /// 按局内角色定义下标排列的目录，包含当前未持有的角色。
    pub characters: Vec<Character>,
    /// 已持有的角色牌，按实例编号与各处站位关联。
    pub cards: Vec<Card>,
    /// 包含空位和特殊单位的实际场格，前台在前，后台在后。
    pub field: Vec<Option<FieldOccupant>>,
    /// 场格列表中前台占用的长度，后台从该下标开始。
    pub front_len: usize,
    /// 当前已激活的连击地格。下标与 field 一致，包括尚未占用的地格。
    pub combo_tiles: Option<crate::traits::ComboTiles>,
    /// 特殊单位的位置、身份及锁定装备。
    pub npcs: Vec<Npc>,
    /// 按位置保留空位的普通备战席。
    pub bench: Vec<Option<Reserve>>,
    /// 临时溢出格，仍有占用时需先整理再开战。
    pub overflow: Vec<Option<Reserve>>,
    /// 当前允许的场格数。缩容后被占用的格子仍可能出现在 [`Self::field`] 中。
    pub field_slot_limit: usize,
    /// 当前允许的总上阵人口，含已生效的修正。
    pub population_limit: usize,
    /// 超出人口和后台场格上限的两项中较大的数量，零表示两项均未超限。
    pub field_overflow: usize,
}

impl From<&RunState> for Board {
    fn from(run: &RunState) -> Self {
        let catalog = run.catalog();
        let characters = (0..catalog.tier_range(4).end)
            .map(|index| {
                let id = catalog.id_at(index);
                let def = catalog.get(id);
                Character {
                    form: run.character_form(id),
                    max_stars: def.max_stars,
                    innate: def.innate_traits.clone(),
                    extra: run.traits.extra_traits(id).to_vec(),
                }
            })
            .collect();
        let cards = run
            .units()
            .map(|(id, &unit)| Card {
                id,
                unit,
                sale_price: run.sale_price(id),
                sellable: run.can_sell_unit(id),
                phainon_flame: run.phainon_flame_value(id),
                equipment_slots: run.equipment_slot_count(id),
                suit: run.suit_equipment(id),
                locked_implant: run.spotlight_implant(id),
                mentor: run.spotlight_mentor(id),
                retreat_remaining: run.retreat_remaining(id),
                retained: run.effects.is_retained(id),
                growth: run.growth_gains(id).unwrap_or_default().to_vec(),
                evolution: run.evolution_boost(id),
                reserve: run.reserve_boost(id),
                battle_traits: run.battle_trait_ids(unit.character),
            })
            .collect();
        Self {
            characters,
            cards,
            field: run.board.field_slots().collect(),
            front_len: run.board.front().len(),
            combo_tiles: crate::traits::ComboTiles::for_lineup(run),
            npcs: run.board.npcs().to_vec(),
            bench: reserve(run, run.board.bench()),
            overflow: reserve(run, run.board.overflow()),
            field_slot_limit: run.field_slot_limit(),
            population_limit: run.population_limit(),
            field_overflow: run.field_overflow(),
        }
    }
}

/// 普通装备及改件的位置和售价。锁定光环改件和共生战衣见 [Card]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquipmentView {
    /// 该件装备的定义、局内编号与当前位置。
    pub item: Equipment,
    /// 当前可出售时的金币收入，无法出售时为 `None`。
    pub sale_price: Option<u32>,
}

/// 已查看且仍有效的阿哈熔炉候选。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reforge {
    /// 打开这组候选时使用的阿哈冶金炉实例。
    pub furnace: ConsumableId,
    /// 本次准备重铸的阿哈装备实例。
    pub target: AhaEquipmentId,
    /// 已按顺序展示的四个同类装备定义编号。
    pub offers: [u32; 4],
}

/// 可用物品。未开启的晶矿只公开实例编号和品质。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    /// 本位面是否还有首次进阶合成判定。产物在合成完成后揭示。
    pub craft_waste_pending: bool,
    /// 普通装备和改件的实例、位置与可售价格。
    pub equipment: Vec<EquipmentView>,
    /// 逐件签发的道具实例，按领取顺序排列。
    pub consumables: Vec<ConsumableInstance>,
    /// 普通拆装扳手剩余次数，精密扳手另按实例保存。
    pub removal_wrench_uses: u32,
    /// 可用于普通装备重铸的冶金炉次数。
    pub furnace_uses: u32,
    /// 当前可使用的好运令牌数，确认推荐选项后扣除。
    pub lucky_tokens: u32,
    /// 各类投影仪分别计数，包括当前找不到使用对象的种类。
    pub projectors: [(crate::items::ProjectorKind, u32); crate::items::ProjectorKind::ALL.len()],
    /// 剩余免战次数，使用条件由当前节点和必选项决定。
    pub battle_skips: u32,
    /// 待开晶矿及其可见品质，具体奖励在开启后揭晓。
    pub crystals: Vec<(CrystalId, CrystalQuality)>,
    /// 尚在阿哈专属部品栏中的装备。
    pub aha_bag: Vec<AhaEquipment>,
    /// 当前生效的阿哈装备槽，按顺序保留空位。
    pub aha_slots: Vec<Option<AhaEquipment>>,
    /// 已查看且仍与原目标和冶金炉匹配的重铸候选。
    pub reforges: Vec<Reforge>,
}

impl From<&RunState> for Inventory {
    fn from(run: &RunState) -> Self {
        Self {
            craft_waste_pending: run.craft_waste_pending(),
            equipment: run
                .items
                .equipment()
                .iter()
                .map(|&item| EquipmentView {
                    sale_price: run.equipment_sale_price(item.instance_id),
                    item,
                })
                .collect(),
            consumables: run.items.consumables().to_vec(),
            removal_wrench_uses: run.items.removal_wrench_uses(),
            furnace_uses: run.items.furnace_uses(),
            lucky_tokens: run.items.lucky_tokens(),
            projectors: run.items.projectors(),
            battle_skips: run.effects.remaining_battle_skips(),
            crystals: run.crystals.pending().collect(),
            aha_bag: run.items.aha_bag().to_vec(),
            aha_slots: run.traits.aha_slots().to_vec(),
            reforges: run
                .items
                .revealed_reforges()
                .map(|(furnace, target, offers)| Reforge {
                    furnace,
                    target,
                    offers,
                })
                .collect(),
        }
    }
}
