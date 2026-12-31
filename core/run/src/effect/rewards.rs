use super::*;
use crate::ResolvedReward;

/// 已经确定内容、将在事件触发时交给玩家的晶矿。提前登记的品质只在发放后可见。
#[derive(Clone, Copy)]
pub(crate) struct CoinCrystal {
    quality: crate::CrystalQuality,
    gold: u32,
}

impl std::fmt::Debug for CoinCrystal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoinCrystal").finish_non_exhaustive()
    }
}

impl Reward {
    pub(crate) fn coin_crystal(quality: crate::CrystalQuality, gold: u32) -> Self {
        Self::CoinCrystal(CoinCrystal { quality, gold })
    }
}

impl RunState {
    pub(crate) fn owned_emblems(&self) -> impl Iterator<Item = u32> + Clone + '_ {
        self.equipment()
            .iter()
            .map(|item| item.definition_id)
            .chain(
                self.npcs()
                    .iter()
                    .flat_map(|npc| npc.equipment.into_iter().flatten()),
            )
            .filter(|&id| crate::generated_run_catalog::star_emblem(id).is_some())
    }

    pub(crate) fn eligible_packs(
        &self,
        packs: TalentPacks,
    ) -> impl Iterator<Item = &'static [RecruitGroup]> + Clone + '_ {
        packs.iter().copied().filter(|pack| {
            pack.iter()
                .all(|g| self.recruitable(g.cost, g.stars).next().is_some())
        })
    }

    fn grant_random_group(&mut self, group: RecruitGroup, draw: Draw<'_>) {
        for _ in 0..group.count {
            let selected =
                crate::sampling::pick(self.recruitable(group.cost, group.stars), &mut *draw);
            if let Some(character) = selected {
                self.grant_reward_unit(crate::Unit {
                    character,
                    stars: group.stars,
                });
            }
        }
    }

    pub(crate) fn grant_effect_reward(&mut self, reward: Reward, draw: Draw<'_>) {
        match reward {
            Reward::TrailblazePower(power) => self.grant_trailblaze_power(power.into()),
            Reward::TalentPack(packs) => {
                let selected = crate::sampling::pick(self.eligible_packs(packs), &mut *draw);
                if let Some(pack) = selected {
                    for &group in pack {
                        self.grant_random_group(group, draw);
                    }
                }
            }
            Reward::SpotlightCredits { changes, refreshes } => {
                self.grant_spotlight_credits(changes, refreshes)
            }
            Reward::RandomCharacters { cost, count } => self.grant_random_group(
                RecruitGroup {
                    cost,
                    stars: 1,
                    count,
                },
                draw,
            ),
            Reward::EmblemCompanion(npc_id) => {
                let pool = crate::generated_run_catalog::STAR_EMBLEMS;
                let gear = crate::sampling::distinct_indices(pool.len(), draw)
                    .map(|index| Some(pool[index]));
                self.add_npc(npc_id, gear);
            }
            Reward::OwnedEmblem => {
                let selected = crate::sampling::pick(self.owned_emblems(), draw);
                if let Some(id) = selected {
                    self.grant_equipment(id);
                }
            }
            Reward::Character(id) => self.grant_reward_character(id),
            Reward::CoinCrystal(CoinCrystal { quality, gold }) => {
                self.add_crystal(quality, [crate::CrystalReward::Coins(gold)]);
            }
            Reward::Companion(npc_id) => {
                self.add_npc(npc_id, [None; 3]);
            }
            Reward::EquippedNpc { npc_id, equipment } => {
                self.add_npc(npc_id, equipment);
            }
            Reward::EquipmentCopies { pool, count } => {
                if count != 0 {
                    let id = pool[draw(pool.len())];
                    self.grant_copies(ResolvedReward::Equipment(id), count);
                }
            }
            Reward::Orb(quality, orb) => self.request_crystal(quality, Some(orb)),
            Reward::Crystal(quality) => self.request_crystal(quality, None),
            Reward::Item(item, n) => self.grant_copies(ResolvedReward::Item(item), n),
            Reward::Boxes(kind, n) => self.grant_copies(ResolvedReward::Box(kind), n),
            Reward::Equipment(id, n) => self.grant_copies(ResolvedReward::Equipment(id), n),
            Reward::Random(kind, n) => self.grant_random_equipment(kind, n.into(), draw),
        }
    }
    pub(crate) fn grant_basic_items(&mut self, count: u32, below: impl FnMut(usize) -> usize) {
        self.grant_random_equipment(crate::EquipmentKind::Basic, count, below);
    }
    pub(crate) fn health_after_gain(&self, amount: u8) -> crate::Health {
        let gain = u32::from(amount);
        crate::Health {
            current: self.health.current.saturating_add(gain),
            maximum: self.health.maximum.saturating_add(gain),
        }
    }
    pub(crate) fn grant_random_equipment(
        &mut self,
        kind: crate::EquipmentKind,
        count: u32,
        mut below: impl FnMut(usize) -> usize,
    ) {
        for _ in 0..count {
            let pool = self.items.aha_definitions(kind);
            self.grant_equipment(pool[below(pool.len())]);
        }
    }
}
