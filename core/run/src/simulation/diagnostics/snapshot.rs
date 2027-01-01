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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub health: u32,
    pub max_health: u32,
    pub shop_locked: bool,
    pub sold_out: Vec<usize>,
    pub train_shop: Option<TrainShopState>,
    pub chamber: crate::traits::Chamber,
    pub jade: Option<crate::traits::JadeMarket>,
    pub projectors: [(crate::items::ProjectorKind, u32); 6],
    pub furnace_uses: u32,
    pub lucky_tokens: u32,
    pub wrench_uses: u32,
    pub shop_prices: Vec<Option<u32>>,
    pub moon_game: Option<crate::traits::MoonGame>,
    pub trait_equipment: Option<crate::items::TraitEquipment>,
    pub financing_refreshes_left: Option<u8>,
    pub craft_waste_pending: bool,
    pub companion_effect: u32,
    pub black_hole_slot: Option<usize>,
    pub turbulent_bench: Option<usize>,
    pub singularity: Option<crate::companion::Singularity>,
    pub npcs: Vec<(u32, usize, [Option<u32>; 3])>,
    pub chosen_tea_event: Option<u32>,
    pub hacked_trotter: bool,
    pub tea_mimic: Option<u32>,
    pub investment_refresh_upgrade: bool,
    pub contract: Option<crate::companion::Contract>,
    pub tea: Vec<crate::companion::TeaOption>,
    pub fury: NodeFury,
    pub plane_fury: Vec<(NodeId, NodeFury)>,
    pub level: u8,
    pub experience: u32,
    pub free_refreshes: u32,
    pub market: Option<crate::companion::MarketTimer>,
    pub aha_offer: Option<SpecialOffer>,
    pub units: Vec<PlacedUnit>,
    pub boxes: Vec<(Position, crate::items::EquipmentBoxKind)>,
    pub investments: Vec<u32>,
    pub silver_wolf_console: Vec<u32>,
    pub svarog: Vec<u32>,
    pub spotlights: Vec<OwnedSpotlight>,
    pub affixes: Vec<u32>,
    pub crystals: Vec<(CrystalNumber, crate::items::CrystalQuality)>,
    pub items: Vec<(ItemNumber, crate::items::Consumable)>,
    pub equipment: Vec<(u32, u32, Location)>,
    pub aha_bag: Vec<(AhaNumber, u32)>,
    pub aha_slots: Vec<Option<(AhaNumber, u32)>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainShopState {
    pub power: u32,
    pub spent: u32,
    pub engine: Option<u32>,
    pub pam_remaining: Option<u32>,
    pub attachment_price: Option<u32>,
    pub enhancement_price: Option<u32>,
    pub open: bool,
    pub shelf: Vec<(usize, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedSpotlight {
    pub id: u32,
    pub role: Option<u32>,
    pub status: crate::effect::EffectStatus,
    pub progress: u8,
    pub refresh_stacks: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedUnit {
    pub number: UnitNumber,
    pub position: Position,
    pub role: Option<u32>,
    pub stars: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    Bag,
    Implant(UnitNumber),
    Equipped(UnitNumber, usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialOffer {
    Miracle(u16),
    Basic(u32),
    Advanced(u32),
    BasicBox,
    RemovalWrench,
    Furnace,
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
        for (position, slot) in run
            .board
            .bench()
            .iter()
            .enumerate()
            .map(|(i, s)| (Position::Bench(i), s))
            .chain(
                run.board
                    .overflow()
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (Position::Overflow(i), s)),
            )
        {
            match slot {
                Some(BenchOccupant::Unit(id)) => place(*id, position),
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
            projectors: crate::items::ProjectorKind::ALL
                .map(|kind| (kind, run.items.projector_uses(kind))),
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
