use crate::{CharacterCatalog, Consumable, RunState, TraitId, TraitKind};
use std::sync::Arc;

const MAX_STARS: u8 = 3;
const TIERS: [usize; 4] = [3, 5, 7, 10];
const CAT_THIEF: u32 = 511;

/// 按基础池、扩展池的传入顺序编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChimeraId(usize);

impl ChimeraId {
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChimeraKind {
    Ordinary,
    Exclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chimera {
    pub id: ChimeraId,
    pub stars: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recruitment {
    pub choices: [ChimeraId; 3],
    pub can_refresh: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct GardenDefinition {
    trait_id: TraitId,
    kinds: Box<[ChimeraKind]>,
    s2_ids: Option<Box<[u32]>>,
    basic_count: usize,
}

#[derive(Clone, Debug)]
pub struct Garden {
    definition: Arc<GardenDefinition>,
    unlocked: usize,
    energy: u32,
    pending: u32,
    offer: Option<Recruitment>,
    residents: Vec<Chimera>,
}

impl Garden {
    pub(super) fn new(definition: &Arc<GardenDefinition>) -> Box<Self> {
        Box::new(Self {
            definition: Arc::clone(definition),
            unlocked: 0,
            energy: 0,
            pending: 0,
            offer: None,
            residents: Vec::new(),
        })
    }

    pub fn energy(&self) -> u32 {
        self.energy
    }
    /// 包含正在查看的这一次。
    pub fn pending(&self) -> u32 {
        self.pending
    }
    pub fn residents(&self) -> &[Chimera] {
        &self.residents
    }
    pub fn offer(&self) -> Option<Recruitment> {
        self.offer
    }

    fn grant(&mut self, id: ChimeraId, mut stars: u8) {
        if self.definition.kinds[id.index()] == ChimeraKind::Exclusive {
            while stars < MAX_STARS {
                let Some(i) = self
                    .residents
                    .iter()
                    .position(|c| c.id == id && c.stars == stars)
                else {
                    break;
                };
                self.residents.swap_remove(i);
                stars += 1;
            }
        }
        self.residents.push(Chimera { id, stars });
    }

    fn draw(&self, expanded: bool, below: impl FnMut(usize) -> usize) -> [ChimeraId; 3] {
        let count = if expanded {
            self.definition.kinds.len()
        } else {
            self.definition.basic_count
        };
        crate::sampling::distinct_indices(count, below).map(ChimeraId)
    }
}

impl CharacterCatalog {
    /// 基础池至少三种。五档起加入扩展池，两个池内的每个位置代表一种奇美拉。
    pub fn set_garden(
        &mut self,
        id: TraitId,
        basic: &[ChimeraKind],
        extra: &[ChimeraKind],
    ) -> bool {
        if self.garden.is_some()
            || basic.len() < 3
            || id.index() >= self.trait_count()
            || self.trait_definition(id).thresholds.as_ref() != TIERS
        {
            return false;
        }
        self.garden = Some(Arc::new(GardenDefinition {
            trait_id: id,
            kinds: [basic, extra].concat().into_boxed_slice(),
            s2_ids: None,
            basic_count: basic.len(),
        }));
        true
    }

    /// 在 [Self::set_garden] 后按基础池、扩展池的顺序一次绑定 S2 奇美拉编号。
    /// 可使用完整名录的子集。每个位置须提供一个唯一且类型匹配的游戏编号。
    /// 校验失败时保留原目录。未绑定的自定义花园沿用招聘和合成规则。
    pub fn bind_s2_chimeras(&mut self, ids: &[u32]) -> bool {
        let Some(garden) = self.garden.as_ref() else {
            return false;
        };
        let definition = self.trait_definition(garden.trait_id);
        if garden.s2_ids.is_some()
            || ids.len() != garden.kinds.len()
            || definition.kind != TraitKind::Faction
            || definition.s2_id.is_some_and(|id| id != 100202)
        {
            return false;
        }
        // 4.8 1d1c113d0，GridFightChimeraInfo 的 ID 和 RoleID。
        // GridFightChimeraShopPool 的行号还包含道具和金币，不能用作奇美拉编号。
        for (index, &id) in ids.iter().enumerate() {
            let kind = match id {
                501 | 503 | 504 | 505 | 508 | 510 | CAT_THIEF => ChimeraKind::Exclusive,
                303 | 307 | 308 | 402 | 403 | 406 | 409 => ChimeraKind::Ordinary,
                _ => return false,
            };
            if garden.kinds[index] != kind || ids[..index].contains(&id) {
                return false;
            }
        }
        let Some(garden) = &mut self.garden else {
            return false;
        };
        Arc::make_mut(garden).s2_ids = Some(ids.into());
        true
    }
}

impl RunState {
    pub fn garden(&self) -> Option<&Garden> {
        self.traits.garden.as_deref()
    }

    /// 只读取羁绊生效时已入住的猫咪神偷。合成消耗的两只已由花园移除。
    /// 不同星级或多只三星共存时按现存个体相加，这一情况仍待实测。
    fn cat_thief_stars(&self) -> impl Iterator<Item = u8> {
        let active = self.garden().and_then(|garden| {
            let status = self.trait_status(garden.definition.trait_id);
            let ids = garden.definition.s2_ids.as_ref()?;
            (status.active_threshold > 0).then_some((garden, ids))
        });
        active.into_iter().flat_map(|(garden, ids)| {
            garden.residents.iter().filter_map(|resident| {
                (ids[resident.id.index()] == CAT_THIEF).then_some(resident.stars)
            })
        })
    }

    /// 4.8 GridFightChimeraInfo 511 的第二项参数。后台赛飞儿的临时基础点数
    /// 随当前花园重新计算，战斗记录倍率和首领奖励共用，战后仅保存实际累计。
    pub fn cipher_bonus_coins(&self) -> u32 {
        if self.cipher_field().is_none() {
            return 0;
        }
        self.cat_thief_stars()
            .map(|stars| [10, 20, 40][usize::from(stars - 1)])
            .sum()
    }

    /// 511 的第一项参数为全队幸运一击率，每星提高十个百分点，赛飞儿离场后仍按花园计算。
    pub fn garden_lucky_hit_rate(&self) -> f64 {
        f64::from(self.cat_thief_stars().map(u32::from).sum::<u32>()) / 10.
    }

    /// 在完整换人结束后检查，避免临时人数触发首次奖励。
    pub(super) fn sync_garden(&mut self) {
        let Some(garden) = &mut self.traits.garden else {
            return;
        };
        let tier = self.traits.counts[garden.definition.trait_id.index()].active_threshold;
        let reached = TIERS.partition_point(|&min| min <= tier);
        if reached <= garden.unlocked {
            return;
        }
        garden.pending += (reached - garden.unlocked) as u32;
        garden.unlocked = reached;
        if tier == 10 {
            for i in 0..garden.definition.kinds.len() {
                garden.grant(ChimeraId(i), 1);
            }
        }
    }

    fn active_garden(&mut self) -> Option<(&mut Garden, usize)> {
        let garden = self.traits.garden.as_deref_mut()?;
        let tier = self.traits.counts[garden.definition.trait_id.index()].active_threshold;
        (tier > 0).then_some((garden, tier))
    }

    pub(crate) fn apply_garden_item(&mut self, item: Consumable, target: Chimera) -> bool {
        let Some((garden, _)) = self.active_garden() else {
            return false;
        };
        let Some(index) = garden
            .residents
            .iter()
            .position(|&resident| resident == target)
        else {
            return false;
        };
        if garden.definition.kinds[target.id.index()] != ChimeraKind::Exclusive {
            return false;
        }
        match item {
            Consumable::ChimeraProjector => garden.grant(target.id, 1),
            Consumable::ChimeraSnack if target.stars < MAX_STARS => {
                garden.residents.swap_remove(index);
                garden.grant(target.id, target.stars + 1);
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn enter_garden_node(&mut self) {
        let Some((garden, tier)) = self.active_garden() else {
            return;
        };
        garden.energy += 1;
        let cost = match tier {
            3 => 4,
            5 => 3,
            _ => 2,
        };
        if garden.energy >= cost {
            garden.energy -= cost;
            garden.pending += 1;
        }
    }

    /// 重复打开保留候选和刷新次数。
    pub fn open_recruitment(&mut self, below: impl FnMut(usize) -> usize) -> Option<Recruitment> {
        let (garden, tier) = self.active_garden()?;
        if garden.pending == 0 {
            return None;
        }
        if garden.offer.is_none() {
            garden.offer = Some(Recruitment {
                choices: garden.draw(tier >= 5, below),
                can_refresh: tier >= 5,
            });
        }
        garden.offer
    }

    pub fn refresh_recruitment(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Option<Recruitment> {
        let (garden, _) = self.active_garden()?;
        if !garden.offer?.can_refresh {
            return None;
        }
        garden.offer = Some(Recruitment {
            choices: garden.draw(true, below),
            can_refresh: false,
        });
        garden.offer
    }

    pub fn recruit_chimera(&mut self, id: ChimeraId) -> bool {
        let Some((garden, _)) = self.active_garden() else {
            return false;
        };
        if !garden
            .offer
            .is_some_and(|offer| offer.choices.contains(&id))
        {
            return false;
        }
        garden.grant(id, 1);
        garden.offer = None;
        garden.pending -= 1;
        true
    }
}

#[cfg(test)]
mod tests;
