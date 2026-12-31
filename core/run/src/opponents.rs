//! 赛季敌方名单。开局可看各位面阵营和候选，具体出场名单随战斗签发。
//!
//! ```
//! use run_core::simulation::{Operation, RunSession};
//! use run_core::session::ActionResult;
//! let mut run = RunSession::new(42);
//! let first = run.rivals()[0];
//! run.submit(run.decision().0, Operation::Choose(0)).unwrap();
//! let ActionResult::Battle(start) = run.submit(run.decision().0, Operation::Start).unwrap() else { unreachable!() };
//! let input = run.game().unwrap().battle_input(start.id).unwrap();
//! assert_eq!(input.opponents.unwrap().rival, first.id);
//! ```
use crate::{
    environment::TrotterTheme,
    rival_catalog::CAMPS,
    route::{NodeFury, NodeKind, ROUTE, RouteNode},
};

/// GridFightCamp.ID。图鉴顺序和阵营编号可能不同。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RivalId(pub u16);

/// GridFightMonster.MonsterID，包含对应位面的首领变体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MonsterId(pub u32);

const SQUAD_ASSASSIN_MONSTER: MonsterId = MonsterId(403202801);

/// 一个位面开局就可见的候选。各类别内部按赛季名单顺序排列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rival {
    pub id: RivalId,
    pub boss: MonsterId,
    pub normals: &'static [MonsterId],
    pub elites: &'static [MonsterId],
}

/// 本场出场顺序，从零开始。重复的怪物编号使用不同实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnId(pub u16);

/// 一个阵位上的怪物。相同配置可多次出场，战斗端为每次出场分配独立实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemySpawn {
    pub id: SpawnId,
    pub monster: MonsterId,
    pub stars: u8,
}

/// 当前可见的单场名单，或遭遇选择界面从左到右的两组名单。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnemyPreview {
    Current(EnemyLineup),
    Encounters([EncounterPreview; 2]),
}

/// 对应一个已展示的遭遇难度。难度和实际阵容一起返回，刷新后按新顺序读取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncounterPreview {
    /// 遭遇分支档位，范围为 1 至 4。
    pub difficulty: u8,
    /// 选中本分支后签发的最终敌人难度，已计入当局修正。
    pub enemy_difficulty: u64,
    pub lineup: EnemyLineup,
}

/// 当前战斗的敌方名单。星级独立于运营计算的敌人难度。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnemyLineup {
    /// 同一遭遇的各分支共享节点状态。
    pub fury: NodeFury,
    pub rival: RivalId,
    pub members: Vec<EnemySpawn>,
    /// 神奇动物本节点额外追加的实例，击败后独立发奖。
    pub bonus_trotter: Option<SpawnId>,
    /// 泡泡狼在当前波次替换的普通怪实例，保留出场顺序。击败后按实例分别结算。
    pub hacked_trotters: Vec<SpawnId>,
    /// 银狼控制台在本次尝试替换的敌人。备战预览时为空。
    pub console_trotters: Vec<SpawnId>,
    /// 主题奖励战的原始巨大扑满。被病毒替换后保留编号，用于领取原有奖励。
    pub giant_trotter: Option<SpawnId>,
}

const SEQUENCE_TROTTER: MonsterId = MonsterId(800205075);

impl EnemyLineup {
    pub(crate) fn squad_assassins(&self) -> impl Iterator<Item = SpawnId> + '_ {
        self.members
            .iter()
            .filter(|m| m.monster == SQUAD_ASSASSIN_MONSTER)
            .map(|m| m.id)
    }

    // 4.8 改件 353405、353505。玩家在「经济严重过热」最后一场奖励战见过巨大扑满被替换。
    pub(crate) fn apply_console(
        &mut self,
        percent: u8,
        last_super: bool,
        mut below: impl FnMut(usize) -> usize,
    ) {
        for member in &mut self.members {
            let eligible = match member.monster.0 {
                800210902 => last_super,
                800205075 | 800205801..=800205803 | 800210901 => false,
                _ => true,
            };
            if eligible && below(100) < usize::from(percent) {
                member.monster = SEQUENCE_TROTTER;
                self.console_trotters.push(member.id);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Camp {
    pub id: RivalId,
    pub normals: &'static [MonsterId],
    pub elites: &'static [MonsterId],
    pub boss: MonsterId,
    pub final_bosses: &'static [MonsterId],
}

impl Camp {
    fn reveal(self, final_plane: bool, draw: &mut impl FnMut(usize) -> usize) -> Rival {
        let boss = if final_plane {
            self.final_bosses[draw(self.final_bosses.len())]
        } else {
            self.boss
        };
        Rival {
            id: self.id,
            boss,
            normals: self.normals,
            elites: self.elites,
        }
    }
}

#[derive(PartialEq, Eq)]
struct Picks {
    normal: [MonsterId; 3],
    elite: [MonsterId; 2],
}

/// 未揭示的节点候选只供签发使用。分叉共享同一份不可变名单。
#[derive(PartialEq, Eq)]
pub(crate) struct Plan {
    /// 固定矿的随机源随敌方名单冻结，不进入预览或战斗输入。
    pub(crate) loot_seed: u64,
    pub rivals: [Rival; 3],
    pub companion: crate::companion::CompanionRoll,
    picks: [Option<Picks>; ROUTE.len()],
    bonus_trotters: [[bool; 4]; ROUTE.len()],
}
impl std::fmt::Debug for Plan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plan")
            .field("rivals", &self.rivals)
            .finish_non_exhaustive()
    }
}
impl Plan {
    #[cfg(test)]
    pub fn draw(fantastic_animals: bool, draw: impl FnMut(usize) -> usize) -> Self {
        Self::generate(0, fantastic_animals, draw)
    }

    pub fn generate(
        loot_seed: u64,
        fantastic_animals: bool,
        mut draw: impl FnMut(usize) -> usize,
    ) -> Self {
        let indices: [usize; 3] = crate::sampling::distinct_indices(CAMPS.len(), &mut draw);
        let rivals = std::array::from_fn(|i| CAMPS[indices[i]].reveal(i == 2, &mut draw));
        let picks = ROUTE.map(|node| {
            if !matches!(node.kind, NodeKind::Battle | NodeKind::Encounter) {
                return None;
            }
            let rival = rivals[usize::from(node.plane() - 1)];
            let normal = crate::sampling::distinct_indices(rival.normals.len(), &mut draw)
                .map(|i| rival.normals[i]);
            let elite = crate::sampling::distinct_indices(rival.elites.len(), &mut draw)
                .map(|i| rival.elites[i]);
            Some(Picks { normal, elite })
        });
        Self {
            loot_seed,
            rivals,
            picks,
            companion: crate::companion::draw(&mut draw),
            // 先定阵容和伙伴，再按节点及遭遇难度独立判定。普通战可能被环境改为遭遇。
            bonus_trotters: ROUTE.map(|node| {
                let levels = match node.kind {
                    NodeKind::Battle | NodeKind::Encounter => 4,
                    NodeKind::Reward => 1,
                    _ => 0,
                };
                std::array::from_fn(|i| fantastic_animals && i < levels && draw(20) == 0)
            }),
        }
    }

    pub fn lineup(
        &self,
        index: usize,
        node: RouteNode,
        level: Option<u8>,
        theme: Option<TrotterTheme>,
        affixes: &[u32],
        hack_wave: bool,
    ) -> Option<EnemyLineup> {
        let kind = node.kind;
        let plane = node.plane();
        let rival = self.rivals[usize::from(plane - 1)];
        let mut members = Vec::with_capacity(6);
        let mut hacked_trotters = Vec::new();
        let mut giant_trotter = None;
        let mut add = |monster, stars| {
            let id = SpawnId(members.len() as u16);
            members.push(EnemySpawn { id, monster, stars });
            id
        };
        // 暂按单组试算。节点被环境或策略替换时使用最终类型，遭遇按所选难度，不按奖励档。
        match kind {
            NodeKind::Supply => return None,
            NodeKind::Boss => {
                add(rival.boss, plane);
            }
            NodeKind::Reward => {
                // 105 和 119 使用特殊扑满阵营。普通奖励关和节点替换暂按序列扑满样本。
                let (small, large) = match theme {
                    Some(TrotterTheme::Normal) => (800205801, Some(800210901)),
                    Some(TrotterTheme::Super) => (800205802, Some(800210902)),
                    None => (800205803, None),
                };
                let count = match node.key.0 {
                    1 if node.key.1 <= 2 => node.key.1,
                    _ => 3,
                };
                for _ in 0..count {
                    add(MonsterId(small), plane);
                }
                if let Some(id) = large {
                    giant_trotter = Some(add(MonsterId(id), plane));
                }
            }
            NodeKind::Battle | NodeKind::Encounter => {
                let picks = self.picks[index].as_ref().expect("combat route");
                let encounter = kind == NodeKind::Encounter;
                let level = level.unwrap_or(1);
                let count = if encounter && level >= 3 { 2 } else { 1 };
                for &monster in &picks.elite[..count] {
                    add(
                        monster,
                        plane + u8::from(encounter && matches!(level, 2 | 4)),
                    );
                }
                let mut normal = picks.normal;
                if hack_wave {
                    normal.fill(SEQUENCE_TROTTER);
                }
                if !encounter {
                    // 刺客只占普通战的出场位。攻击效果由战斗端处理。
                    for (slot, monster) in
                        normal
                            .iter_mut()
                            .rev()
                            .zip(affixes.iter().filter_map(|id| match id {
                                4013 => Some(MonsterId(4032028)),
                                4035 => Some(SQUAD_ASSASSIN_MONSTER),
                                _ => None,
                            }))
                    {
                        *slot = monster;
                    }
                }
                for monster in normal {
                    let id = add(monster, plane);
                    if hack_wave && monster == SEQUENCE_TROTTER {
                        hacked_trotters.push(id);
                    }
                }
            }
        }
        let branch = if kind == NodeKind::Encounter {
            usize::from(level.unwrap_or(1).checked_sub(1)?)
        } else {
            0
        };
        let bonus_trotter = if *self.bonus_trotters[index].get(branch)? && kind != NodeKind::Boss {
            // GridFightMonster 的序列扑满，具体天赋绑定和星级暂按训练规则。
            let id = SpawnId(members.len() as u16);
            members.push(EnemySpawn {
                id,
                monster: SEQUENCE_TROTTER,
                stars: plane,
            });
            Some(id)
        } else {
            None
        };
        Some(EnemyLineup {
            fury: node.fury,
            rival: rival.id,
            members,
            bonus_trotter,
            hacked_trotters,
            console_trotters: Vec::new(),
            giant_trotter,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_rival_has_a_valid_pool_and_plane_specific_bosses() {
        for (i, camp) in CAMPS.iter().enumerate() {
            assert!(!CAMPS[..i].iter().any(|c| c.id == camp.id));
            assert!(camp.normals.len() >= 3 && camp.elites.len() >= 2);
            let mut ids = std::collections::HashSet::new();
            for id in camp
                .normals
                .iter()
                .chain(camp.elites)
                .chain(camp.final_bosses)
                .chain([&camp.boss])
            {
                assert!(id.0 > 0 && ids.insert(id));
            }
            assert_eq!(camp.reveal(false, &mut |_| unreachable!()).boss, camp.boss);
            for (j, id) in camp.final_bosses.iter().enumerate() {
                assert_eq!(camp.reveal(true, &mut |_| j).boss, *id);
            }
        }
    }
    #[test]
    fn route_replacements_use_current_node_and_active_assassins() {
        let plan = Plan::draw(false, |_| 0);
        for (i, node) in ROUTE.iter().enumerate() {
            let rival = plan.rivals[usize::from(node.plane() - 1)];
            let lineup = plan.lineup(i, *node, Some(3), None, &[4013, 4035], false);
            if node.kind == NodeKind::Supply {
                assert!(lineup.is_none());
                continue;
            }
            let enemies = lineup.unwrap();
            assert_eq!(enemies.rival, rival.id);
            assert!(!enemies.members.is_empty());
            if node.kind == NodeKind::Boss {
                assert_eq!(enemies.members[0].monster, rival.boss);
            }
            if node.kind == NodeKind::Battle {
                assert_eq!(enemies.members[3].monster, MonsterId(4032028));
                assert_eq!(enemies.members[2].monster, MonsterId(403202801));
                for level in 1..=4 {
                    let group = plan
                        .lineup(
                            i,
                            RouteNode {
                                kind: NodeKind::Encounter,
                                ..*node
                            },
                            Some(level),
                            None,
                            &[4013, 4035],
                            false,
                        )
                        .unwrap();
                    assert_eq!(group.members.len(), if level <= 2 { 4 } else { 5 });
                    assert!(group.members.iter().all(|s| (1..=4).contains(&s.stars)
                        && (rival.elites.contains(&s.monster)
                            || rival.normals.contains(&s.monster))));
                }
                assert_eq!(
                    plan.lineup(
                        i,
                        RouteNode {
                            kind: NodeKind::Reward,
                            ..*node
                        },
                        None,
                        None,
                        &[],
                        true,
                    )
                    .unwrap()
                    .members[0]
                        .monster,
                    MonsterId(800205803)
                );
            }
        }
    }
}

#[test]
fn console_rolls_keep_ids_stars_and_existing_trotters() {
    let plan = Plan::draw(true, |_| 0);
    let mut enemies = plan.lineup(2, ROUTE[2], None, None, &[4035], true).unwrap();
    let preview = enemies.clone();
    let mut rolls = [15, 14].into_iter();
    enemies.apply_console(15, false, |upper| {
        assert_eq!(upper, 100);
        rolls.next().unwrap()
    });
    assert_eq!(rolls.next(), None);
    assert_eq!(enemies.hacked_trotters, [SpawnId(1), SpawnId(2)]);
    assert_eq!(enemies.bonus_trotter, Some(SpawnId(4)));
    assert_eq!(enemies.console_trotters, [SpawnId(3)]);
    for (before, after) in preview.members.iter().zip(&enemies.members) {
        assert_eq!((before.id, before.stars), (after.id, after.stars));
        if after.id == SpawnId(3) {
            assert_eq!(before.monster.0, 403202801);
            assert_eq!(after.monster, SEQUENCE_TROTTER);
        } else {
            assert_eq!(before, after);
        }
    }
    let mut reward = plan
        .lineup(0, ROUTE[0], None, Some(TrotterTheme::Super), &[], false)
        .unwrap();
    reward.apply_console(30, false, |_| panic!("already trotter"));
    assert!(reward.console_trotters.is_empty());
}

#[test]
fn virus_converts_normals_on_each_encounter_branch_and_protects_assassins() {
    let plan = Plan::draw(true, |_| 0);
    for (i, node) in ROUTE.iter().copied().enumerate() {
        for level in 1..=4 {
            let Some(mut base) = plan.lineup(i, node, Some(level), None, &[4013, 4035], false)
            else {
                continue;
            };
            let infected = plan
                .lineup(i, node, Some(level), None, &[4013, 4035], true)
                .unwrap();
            let start = if node.kind == NodeKind::Encounter && level >= 3 {
                2
            } else {
                1
            };
            let count = match node.kind {
                NodeKind::Battle => 1,
                NodeKind::Encounter => 3,
                _ => 0,
            };
            for member in base.members.iter_mut().skip(start).take(count) {
                member.monster = SEQUENCE_TROTTER;
                base.hacked_trotters.push(member.id);
            }
            assert_eq!(infected, base);
        }
    }
}
#[test]
fn bonus_trotter_is_an_independent_one_in_twenty_extra_slot() {
    let base = Plan::draw(false, |_| 0);
    for roll in 0..20 {
        let mut calls = 0;
        let mut regular_draws = 0;
        let plain = Plan::draw(false, |_| {
            regular_draws += 1;
            0
        });
        let plan = Plan::draw(true, |n| {
            calls += 1;
            if calls <= regular_draws {
                0
            } else {
                assert_eq!(n, 20);
                roll
            }
        });
        assert_eq!(plain.rivals, plan.rivals);
        assert_eq!(plain.companion, plan.companion);
        for (i, node) in ROUTE.iter().enumerate() {
            let original = base.lineup(i, *node, Some(4), None, &[4013, 4035], false);
            let Some(mut actual) = plan.lineup(i, *node, Some(4), None, &[4013, 4035], false)
            else {
                assert_eq!(node.kind, NodeKind::Supply);
                continue;
            };
            if roll == 0 && node.kind != NodeKind::Boss {
                let bonus = actual.members.pop().unwrap();
                assert_eq!(actual.bonus_trotter.take(), Some(bonus.id));
                assert_eq!(bonus.id, SpawnId(actual.members.len() as u16));
                assert_eq!(bonus.monster, MonsterId(800205075));
            }
            assert_eq!(Some(actual), original);
        }
    }
}

#[test]
fn encounter_trotters_are_bound_to_the_revealed_difficulty() {
    let mut plan = Plan::draw(false, |_| 0);
    let index = ROUTE
        .iter()
        .position(|n| n.kind == NodeKind::Encounter)
        .unwrap();
    plan.bonus_trotters[index] = [false, true, false, true];
    for level in [2, 1, 3, 4, 2] {
        let lineup = plan
            .lineup(index, ROUTE[index], Some(level), None, &[], false)
            .unwrap();
        assert_eq!(lineup.bonus_trotter.is_some(), level % 2 == 0);
    }
}
