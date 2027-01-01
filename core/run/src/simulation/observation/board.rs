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
    pub form: CharacterForm,
    pub max_stars: u8,
    pub innate: Box<[TraitId]>,
    pub extra: Vec<TraitId>,
}

/// 一张已持有的卡。具体位置由 [Board] 的各格记录。
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: UnitId,
    pub unit: Unit,
    pub sale_price: u32,
    pub sellable: bool,
    /// 薪火转化表数值，当前可转化对象以操作表为准。
    pub phainon_flame: Option<u32>,
    pub equipment_slots: usize,
    pub suit: Option<[Equipment; 3]>,
    pub locked_implant: Option<SpotlightImplant>,
    pub mentor: Option<UnitId>,
    pub retreat_remaining: Option<u8>,
    pub retained: bool,
    pub growth: Vec<GrowthGain>,
    pub evolution: Option<EvolutionBoost>,
    pub reserve: Option<ReserveBoost>,
    /// 当前计入战斗的羁绊配置编号，含星徽和特殊羁绊规则。
    pub battle_traits: Vec<u32>,
}

/// 已查看的武装箱或聘用书，按四选一的顺序排列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxContents {
    Equipment([u32; 4]),
    Hiring([CharacterId; 4]),
}

/// 备战席与溢出区的非空格。首次查看前，箱子只显示种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reserve {
    Unit(UnitId),
    Box {
        kind: EquipmentBoxKind,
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
    pub characters: Vec<Character>,
    pub cards: Vec<Card>,
    pub field: Vec<Option<FieldOccupant>>,
    pub front_len: usize,
    /// 当前已激活的连击地格。下标与 field 一致，包括尚未占用的地格。
    pub combo_tiles: Option<crate::traits::ComboTiles>,
    pub npcs: Vec<Npc>,
    pub bench: Vec<Option<Reserve>>,
    pub overflow: Vec<Option<Reserve>>,
    pub field_slot_limit: usize,
    pub population_limit: usize,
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
    pub item: Equipment,
    pub sale_price: Option<u32>,
}

/// 已查看且仍有效的阿哈熔炉候选。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reforge {
    pub furnace: ConsumableId,
    pub target: AhaEquipmentId,
    pub offers: [u32; 4],
}

/// 可用物品。未开启的晶矿只公开实例编号和品质。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    /// 本位面是否还有首次进阶合成判定。产物在合成完成后揭示。
    pub craft_waste_pending: bool,
    pub equipment: Vec<EquipmentView>,
    pub consumables: Vec<ConsumableInstance>,
    pub removal_wrench_uses: u32,
    pub furnace_uses: u32,
    pub lucky_tokens: u32,
    /// 各类投影仪分别计数，包括当前找不到使用对象的种类。
    pub projectors: [(crate::items::ProjectorKind, u32); crate::items::ProjectorKind::ALL.len()],
    pub battle_skips: u32,
    pub crystals: Vec<(CrystalId, CrystalQuality)>,
    pub aha_bag: Vec<AhaEquipment>,
    pub aha_slots: Vec<Option<AhaEquipment>>,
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
            projectors: crate::items::ProjectorKind::ALL
                .map(|kind| (kind, run.items.projector_uses(kind))),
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
