//! 赛季敌方名单。开局可看各位面阵营和候选，具体出场名单随战斗签发。
//!
//! ```
//! use run_core::simulation::{Operation, RunSession};
//! use run_core::route::session::ActionResult;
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

/// 一个位面开局就可见的候选。各类别内部按赛季名单顺序排列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rival {
    /// 本位面的阵营配置编号。
    pub id: RivalId,
    /// 本位面使用的首领变体。
    pub boss: MonsterId,
    /// 生成普通怪物阵位时可选的怪物定义。
    pub normals: &'static [MonsterId],
    /// 生成精英阵位时可选的怪物定义。
    pub elites: &'static [MonsterId],
}

/// 本场出场顺序，从零开始。重复的怪物编号使用不同实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnId(pub u16);

/// 一个阵位上的怪物。相同配置可多次出场，战斗端为每次出场分配独立实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemySpawn {
    /// 本场的出场序号，同一怪物多次出场时据此区分。
    pub id: SpawnId,
    /// 签发时该阵位实际使用的怪物定义。
    pub monster: MonsterId,
    /// 该次出场的星级。敌人难度由战斗输入另外给出。
    pub stars: u8,
}

/// 当前可见的单场名单，或遭遇选择界面从左到右的两组名单。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnemyPreview {
    /// 当前节点已揭示的一组敌人。
    Current(EnemyLineup),
    /// 遭遇选择中按展示顺序排列的两组预览。
    Encounters([EncounterPreview; 2]),
}

/// 对应一个已展示的遭遇难度。难度和实际阵容一起返回，刷新后按新顺序读取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncounterPreview {
    /// 遭遇分支档位，范围为 1 至 4。
    pub difficulty: u8,
    /// 选中本分支后签发的最终敌人难度，已计入当局修正。
    pub enemy_difficulty: u64,
    /// 选择这一档遭遇时使用的出场名单。
    pub lineup: EnemyLineup,
}

/// 当前战斗的敌方名单。星级独立于运营计算的敌人难度。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnemyLineup {
    /// 同一遭遇的各分支共享节点状态。
    pub fury: NodeFury,
    /// 生成本场名单的阵营编号。
    pub rival: RivalId,
    /// 按出场顺序排列的敌人实例，允许重复的怪物定义。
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
    /// 开局抽取三个位面的对手，再按路线确定各战斗的候选。`loot_seed` 只用于按节点还原固定掉落。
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

    /// 按路线原下标和替换后的节点类型组织出场顺序。遭遇传入选中的难度，补给返回 `None`。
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
                                4035 => Some(MonsterId(403202801)),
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
mod tests;
