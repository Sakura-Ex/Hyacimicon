use crate::{
    CharacterId, RunState,
    traits::{Chimera, ChimeraId, MoonLordProgress, TraitId, TraitKind, TraitStatus, WishProgress},
};

/// 羁绊按定义表下标排列，保留尚未激活的羁绊，便于比较换人前后的门槛。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synergy {
    pub id: TraitId,
    pub s2_id: Option<u32>,
    pub kind: TraitKind,
    pub thresholds: Box<[usize]>,
    pub status: TraitStatus,
    pub targets: Vec<CharacterId>,
    pub active_targets: Vec<CharacterId>,
}

/// 花园居民、尚未兑现的金币和已展示的招聘对象。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Garden {
    pub energy: u32,
    pub pending: u32,
    pub residents: Vec<Chimera>,
    pub promises: Vec<(u16, u16)>,
    pub visible_ids: Vec<(ChimeraId, u32)>,
}

/// 羁绊和角色机制当前的累计值。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Traits {
    pub synergies: Vec<Synergy>,
    pub equipment: Option<crate::items::TraitEquipment>,
    pub moon_lord: Option<MoonLordProgress>,
    pub chamber: crate::traits::Chamber,
    pub moon_game: Option<crate::traits::MoonGame>,
    pub wish: Option<WishProgress>,
    pub phainon_flame: u32,
    pub phainon_sacrifice_used: bool,
    pub svarog_active: bool,
    pub svarog_entered_nodes: usize,
    pub feixiao_merit: u32,
    pub cipher_coins: u32,
    /// 已结算的波提欧、巡猎三月七、海瑟音、那刻夏和绯英成长。
    pub growth: crate::route::session::CharacterGrowth,
    pub imbibitor_options: Vec<TraitId>,
    pub imbibitor_traits: Vec<TraitId>,
    pub pending_silver_wolf_star: Option<u8>,
    pub silver_wolf_console: Vec<u32>,
    pub svarog_pending: usize,
    pub svarog_enhancements: Vec<u32>,
    pub garden: Option<Garden>,
}

impl Traits {
    pub(super) fn visible(run: &RunState, menu: &super::Menu) -> Self {
        let catalog = run.catalog();
        let synergies = (0..catalog.trait_count())
            .map(|index| {
                let id = TraitId::from_index(index);
                let def = catalog.trait_definition(id);
                Synergy {
                    id,
                    s2_id: def.s2_id,
                    kind: def.kind,
                    thresholds: def.thresholds.clone(),
                    status: run.traits.status(id),
                    targets: run.traits.targets(id).to_vec(),
                    active_targets: run.active_trait_targets(id).to_vec(),
                }
            })
            .collect();
        let garden = run.traits.garden().map(|g| {
            // 招聘可能已抽取，当前决策仍在处理改装或换位。
            let candidates = match menu {
                super::Menu::Chimeras(offer) => &offer.choices[..],
                _ => &[],
            };
            let mut visible_ids = Vec::new();
            for id in g
                .residents()
                .iter()
                .map(|c| c.id)
                .chain(candidates.iter().filter_map(|entry| entry.chimera()))
            {
                if let Some(number) = g.s2_id(id)
                    && !visible_ids.contains(&(id, number))
                {
                    visible_ids.push((id, number));
                }
            }
            Garden {
                energy: g.energy(),
                pending: g.pending(),
                residents: g.residents().to_vec(),
                promises: g.promised_gold().to_vec(),
                visible_ids,
            }
        });
        Self {
            synergies,
            equipment: run.trait_equipment(),
            garden,
            moon_lord: run.traits.moon_lord_progress(),
            chamber: run.chamber(),
            moon_game: run.moon_game(),
            wish: run.traits.wish_progress(),
            phainon_flame: run.traits.phainon_flame(),
            phainon_sacrifice_used: run.traits.phainon_sacrifice_used(),
            svarog_active: run.traits.svarog_progress().active,
            svarog_entered_nodes: run.traits.svarog_progress().entered_nodes,
            feixiao_merit: run.feixiao_merit(),
            cipher_coins: run.cipher_coins(),
            growth: run.battle_counters().growth,
            imbibitor_options: run.imbibitor_options().to_vec(),
            imbibitor_traits: run.imbibitor_traits().to_vec(),
            pending_silver_wolf_star: run.pending_silver_wolf_star(),
            silver_wolf_console: run.traits.silver_wolf_console().to_vec(),
            svarog_pending: run.traits.svarog_progress().pending,
            svarog_enhancements: run.traits.svarog_progress().enhancements.clone(),
        }
    }
}
