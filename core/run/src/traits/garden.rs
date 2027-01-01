use crate::{
    RunState,
    board::CharacterCatalog,
    items::Consumable,
    traits::{TraitId, TraitKind},
};
use std::sync::Arc;

const MAX_STARS: u8 = 3;
const TIERS: [usize; 4] = [3, 5, 7, 10];
mod battle;
pub use battle::{BattleChimera, BattleGarden, ChimeraEffect, ChimeraTrigger};

/// 按基础池、扩展池的传入顺序编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChimeraId(usize);

impl ChimeraId {
    /// 返回本局居民定义池中的零基下标，基础池在前，扩展池在后。
    pub fn index(self) -> usize {
        self.0
    }
}

/// 决定居民能否合成和接受专属道具的类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChimeraKind {
    /// 普通居民，保留各个独立个体。
    Ordinary,
    /// 可合成并使用花园专属道具的角色专属居民。
    Exclusive,
}

/// 一只已入住的奇美拉。相同种类和星级可以同时存在。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chimera {
    /// 本局花园内的居民种类编号。
    pub id: ChimeraId,
    /// 当前星级，合成后最高三星。
    pub stars: u8,
}

/// 奇美拉商店的单格内容。道具和金币与居民共用一次招聘机会。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecruitmentChoice {
    /// 选择指定种类的一星奇美拉入住。
    Chimera(ChimeraId),
    /// 领取奇美拉投影仪，之后指定复制对象。
    Projector,
    /// 领取奇巧零食，之后指定升星对象。
    Snack,
    /// 选择后直接领取指定数量的金币。
    Coins(u32),
}
impl RecruitmentChoice {
    /// 可入住的居民编号。道具和金币没有居民编号。
    pub fn chimera(self) -> Option<ChimeraId> {
        match self {
            Self::Chimera(id) => Some(id),
            _ => None,
        }
    }
    #[cfg(feature = "diagnostics")]
    pub(crate) fn pool_id(self) -> u32 {
        match self {
            Self::Chimera(id) => {
                // GridFightChimeraShopPool 的 8、9 两行空缺。
                let n = u32::try_from(id.index()).expect("S2 garden index fits u32");
                if n < 7 { n + 1 } else { n + 3 }
            }
            Self::Projector => 17,
            Self::Snack => 18,
            Self::Coins(_) => 19,
        }
    }
}

/// 当前一次招聘的可见选项，三格共用一次领取机会。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recruitment {
    /// 按显示位置排列的居民、道具或金币。
    pub choices: [RecruitmentChoice; 3],
    /// 本轮是否还允许整组重抽。
    pub can_refresh: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct GardenDefinition {
    trait_id: TraitId,
    kinds: Box<[ChimeraKind]>,
    s2_ids: Option<Box<[u32]>>,
    basic_count: usize,
}

/// 本局奇兽花园的能量、待招聘次数、已展示候选与在住居民。
#[derive(Clone, Debug)]
pub struct Garden {
    definition: Arc<GardenDefinition>,
    unlocked: usize,
    energy: u32,
    pending: u32,
    offer: Option<Recruitment>,
    residents: Vec<Chimera>,
    release_damage: u32,
    promises: Vec<(u16, u16)>,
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
            release_damage: 0,
            promises: Vec::new(),
        })
    }

    /// S2 招聘池对应的奇美拉编号。自定义花园可以省略绑定。
    pub fn s2_id(&self, id: ChimeraId) -> Option<u32> {
        self.definition.s2_ids.as_ref()?.get(id.index()).copied()
    }

    /// 当前累积且尚未兑换招聘机会的花园能量。
    pub fn energy(&self) -> u32 {
        self.energy
    }
    /// 包含正在查看的这一次。
    pub fn pending(&self) -> u32 {
        self.pending
    }
    /// 返回当前在住个体，合成消耗的居民会从列表中移除。
    pub fn residents(&self) -> &[Chimera] {
        &self.residents
    }
    /// 返回已展开的本轮候选。待招聘次数为正时也可能尚未展开。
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
        if let Some(number) = self.s2_id(id)
            && let ChimeraEffect::DelayedGold { entries, gold } =
                *crate::generated_run_catalog::chimera_effect(number, stars)
        {
            self.promises.push((entries, gold));
        }
    }

    /// 每只「画饼王」还有几次生效入场及到期金币。花园失活时倒计时暂停。
    pub fn promised_gold(&self) -> &[(u16, u16)] {
        &self.promises
    }

    fn entry_gold(&mut self) -> u32 {
        let mut total = self
            .bound_residents()
            .filter_map(|r| match *r.effect {
                ChimeraEffect::EntryGold(gold) => Some(u32::from(gold)),
                _ => None,
            })
            .fold(0u32, u32::saturating_add);
        self.promises.retain_mut(|(left, gold)| {
            *left = left.saturating_sub(1);
            if *left == 0 {
                total = total.saturating_add(u32::from(*gold));
            }
            *left != 0
        });
        total
    }

    fn release(&mut self, gold: u16, damage: u16) -> u32 {
        let stars = self
            .residents
            .drain(..)
            .map(|r| u32::from(r.stars))
            .fold(0u32, u32::saturating_add);
        self.promises.clear();
        self.release_damage = stars.saturating_mul(damage.into());
        stars.saturating_mul(gold.into())
    }

    fn draw(&self, expanded: bool, below: impl FnMut(usize) -> usize) -> [RecruitmentChoice; 3] {
        let count = if expanded {
            self.definition.kinds.len()
        } else {
            self.definition.basic_count
        };
        use RecruitmentChoice::*;
        // 按 4.8 配置顺序，5 人档先开放普通奇美拉，再加入 17–19 三格奖励。
        const GOODS: [RecruitmentChoice; 3] = [Projector, Snack, Coins(3)];
        let extra = if expanded && self.definition.s2_ids.is_some() {
            GOODS.len()
        } else {
            0
        };
        crate::sampling::distinct_indices(count + extra, below).map(|i| {
            if i < count {
                Chimera(ChimeraId(i))
            } else {
                GOODS[i - count]
            }
        })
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
        for (index, &id) in ids.iter().enumerate() {
            let Some(&(_, kind)) = crate::generated_run_catalog::CHIMERAS
                .iter()
                .find(|&&(number, _)| number == id)
            else {
                return false;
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

impl super::Traits {
    /// 返回已登记的奇兽花园。羁绊暂时失活时仍可查询保留的居民和进度。
    pub fn garden(&self) -> Option<&Garden> {
        self.garden.as_deref()
    }

    /// 花园提供的全队幸运一击率，0.1 表示 10%。已含在 [BattleGarden::team] 中。
    pub fn garden_lucky_hit_rate(&self) -> f64 {
        let percent = self
            .active_residents()
            .filter_map(|r| match *r.effect {
                ChimeraEffect::Exclusive { team, .. } => Some(team.lucky_chance),
                _ => None,
            })
            .fold(0u16, u16::saturating_add);
        f64::from(percent) / 100.
    }

    /// 在完整换人结束后检查，避免临时人数触发首次奖励。
    pub(super) fn sync_garden(&mut self) {
        let Some(garden) = &mut self.garden else {
            return;
        };
        let tier = self.counts[garden.definition.trait_id.index()].active_threshold;
        let reached = TIERS.partition_point(|&min| min <= tier);
        if reached <= garden.unlocked {
            return;
        }
        garden.pending = garden
            .pending
            .saturating_add((reached - garden.unlocked) as u32);
        garden.unlocked = reached;
        if tier == 10 {
            for i in 0..garden.definition.kinds.len() {
                garden.grant(ChimeraId(i), 1);
            }
        }
    }

    fn active_garden(&mut self) -> Option<(&mut Garden, usize)> {
        let garden = self.garden.as_deref_mut()?;
        let tier = self.counts[garden.definition.trait_id.index()].active_threshold;
        (tier > 0).then_some((garden, tier))
    }

    pub(crate) fn grant_garden_energy(&mut self, amount: u32) {
        if let Some(garden) = &mut self.garden {
            garden.energy = garden.energy.saturating_add(amount);
        }
    }

    pub(crate) fn garden_refreshes(&self) -> u32 {
        self.active_residents()
            .filter_map(|r| match *r.effect {
                ChimeraEffect::ImperfectRefresh(count) => Some(u32::from(count)),
                _ => None,
            })
            .fold(0u32, u32::saturating_add)
    }

    pub(crate) fn garden_five_cost(&self) -> u8 {
        self.active_residents()
            .filter_map(|r| match *r.effect {
                ChimeraEffect::FiveCostChance(points) => Some(points),
                _ => None,
            })
            .fold(0u8, u8::saturating_add)
            .min(100)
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

    pub(crate) fn recruitment(&self) -> Option<Recruitment> {
        let garden = self.garden()?;
        if self.status(garden.definition.trait_id).active_threshold == 0 {
            return None;
        }
        garden.offer()
    }

    /// 重复打开保留候选和刷新次数。
    pub(crate) fn open_recruitment(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Option<Recruitment> {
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

    pub(crate) fn refresh_recruitment(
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
}

impl RunState {
    /// 后台赛飞儿的基础点数加成，只统计当前花园未被合成消耗的个体。
    pub fn cipher_bonus_coins(&self) -> u32 {
        if self.cipher_field().is_none() {
            return 0;
        }
        self.traits
            .active_residents()
            .filter_map(|r| match *r.effect {
                ChimeraEffect::Exclusive { cipher_coins, .. } => Some(u32::from(cipher_coins)),
                _ => None,
            })
            .fold(0u32, u32::saturating_add)
    }

    pub(crate) fn enter_garden_node(&mut self) {
        let Some((garden, tier)) = self.traits.active_garden() else {
            return;
        };
        garden.energy = garden.energy.saturating_add(1);
        let cost = crate::generated_run_catalog::recruitment_cost(tier);
        if garden.energy >= cost {
            garden.energy = garden.energy.saturating_sub(cost);
            garden.pending = garden.pending.saturating_add(1);
        }
        let gold = garden.entry_gold();
        self.economy.credit(gold);
    }

    /// 从当前候选招聘一只。选中「严酷恶魔」时交换生命与金币，扣血产生的随机奖励
    /// 由 [Self::resolve_shop_rewards] 结清。选中「自由之角」时按原有成员的总星数结算。
    pub fn recruit_chimera(&mut self, id: ChimeraId) -> bool {
        self.choose_recruitment(RecruitmentChoice::Chimera(id))
    }

    /// 按当前一轮的候选领取一格。道具进入部品栏，之后使用时再选择居民。
    pub fn choose_recruitment(&mut self, choice: RecruitmentChoice) -> bool {
        let Some((garden, _)) = self.traits.active_garden() else {
            return false;
        };
        if !garden
            .offer
            .is_some_and(|offer| offer.choices.contains(&choice))
        {
            return false;
        }
        garden.offer = None;
        garden.pending = garden.pending.saturating_sub(1);
        let id = match choice {
            RecruitmentChoice::Chimera(id) => id,
            RecruitmentChoice::Coins(amount) => {
                self.economy.credit(amount);
                return true;
            }
            RecruitmentChoice::Projector => {
                self.grant_consumable(Consumable::ChimeraProjector);
                return true;
            }
            RecruitmentChoice::Snack => {
                self.grant_consumable(Consumable::ChimeraSnack);
                return true;
            }
        };
        // 招聘才触发交换和遣散，十人档全体集结保留所有个体。
        let effect = garden
            .s2_id(id)
            .map(|number| crate::generated_run_catalog::chimera_effect(number, 1));
        let payout = if let Some(&ChimeraEffect::Release { gold, damage }) = effect {
            garden.release(gold, damage)
        } else {
            0
        };
        garden.grant(id, 1);
        if matches!(effect, Some(ChimeraEffect::Exchange)) {
            self.exchange_health_and_coins();
        } else {
            self.economy.credit(payout);
        }
        true
    }
}

#[cfg(test)]
mod tests;
