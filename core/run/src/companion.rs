//! 4.8 S2 奇遇伙伴。模拟仅抽取已有结算路径的变体。
//!
//! ```
//! use run_core::simulation::{RunSession, Operation};
//! let mut game=RunSession::new(42);
//! let pal=game.companion();
//! game.submit(game.decision().0,Operation::Refresh).unwrap();
//! assert_eq!(game.companion(),pal);
//! ```
use crate::{
    CharacterId, Consumable, RunState,
    route::{NodeId, NodeKind, RouteNode},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionId(pub u8);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionEffectId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Companion {
    pub id: CompanionId,
    pub effect: CompanionEffectId,
}

pub(crate) const NODE_HACK: CompanionEffectId = CompanionEffectId(111002);

// GridFightPetPal.EffIDList，1 号没有效果。暂按伙伴等权，再按可用变体等权。
const EFFECTS: [&[u32]; 11] = [
    &[102001, 102002, 102003, 102004, 102005, 102006, 102007],
    &[103002, 103004, 103006, 103007, 103008, 103001, 103005],
    &[104001, 104002, 104003, 104004],
    &[105003, 105004, 105006, 105007, 105001, 105002, 105005],
    &[
        106001, 106002, 106007, 106005, 106006, 106003, 106004, 106008, 106009,
    ],
    &[107002, 107003, 107004, 107001, 107005],
    &[108001, 108002, 108003, 108004, 108005],
    &[109001, 109002, 109003, 109004, 109005, 109006, 109007],
    &[110001, 110002, 110003, 110004],
    &[111006, 111007, 111001, 111003, 111004, 111005],
    &[
        112001, 112002, 112003, 112004, 112005, 112006, 112007, 112008,
    ],
];
/// 泡泡狼在 A7 起增加节点骇入。难度切换沿用同一次预抽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompanionRoll {
    regular: Companion,
    hack: bool,
}

impl CompanionRoll {
    #[cfg(test)]
    pub(crate) fn fixture(effect: u32) -> Self {
        let i = EFFECTS
            .iter()
            .position(|pool| pool.contains(&effect))
            .expect("eligible companion");
        Self {
            regular: Companion {
                id: CompanionId(i as u8 + 2),
                effect: CompanionEffectId(effect),
            },
            hack: false,
        }
    }

    /// 4.8 GridFightSeasonTalent 4032 无参数。暂按 20% 将同伴的普通事件换成
    /// 同类加强版，不改变伙伴、茶歇所在节点或其他伙伴的抽取概率。
    pub(crate) fn try_lucky(&mut self, mut draw: impl FnMut(usize) -> usize) {
        let next = match self.regular.effect.0 {
            102001..=102003 => 102007,                    // 首次免败变成每个位面一次
            104001 | 104002 => self.regular.effect.0 + 2, // 同位面的特殊咖啡
            105006 => 105007,                             // 高规格机械支援
            109001 => 109002,                             // 双星徽
            112005 | 112006 => self.regular.effect.0 + 2, // 同位面的幸运宝库
            _ => return,
        };
        if draw(100) < 20 {
            self.regular.effect = CompanionEffectId(next);
        }
    }

    pub(crate) fn select(self, has_fury: bool) -> Companion {
        if self.hack && has_fury {
            Companion {
                effect: NODE_HACK,
                ..self.regular
            }
        } else {
            self.regular
        }
    }
}

pub(crate) fn draw(draw: &mut impl FnMut(usize) -> usize) -> CompanionRoll {
    let i = draw(EFFECTS.len());
    let id = CompanionId(i as u8 + 2);
    let effects = EFFECTS[i];
    // 泡泡狼用 n × (n + 1) 个等概率结果兼容两种难度。低难按余数分组，
    // 高难将最后 n 个结果分给额外的节点骇入，切换难度时保留同一次预抽。
    let variants = if id == CompanionId(11) {
        effects.len() + 1
    } else {
        1
    };
    let roll = draw(effects.len() * variants);
    CompanionRoll {
        regular: Companion {
            id,
            effect: CompanionEffectId(effects[roll % effects.len()]),
        },
        hack: roll >= effects.len() * effects.len(),
    }
}
impl Companion {
    pub(crate) fn tea(self, node: NodeId) -> bool {
        let plane = match node {
            NodeId(1, 8) => 1,
            NodeId(p @ (2 | 3), 6) => p,
            _ => return false,
        };
        match self.effect.0 {
            102004..=102006
            | 103005
            | 103006
            | 104001
            | 104003
            | 106003
            | 106008
            | 107001
            | 108004
            | 111001
            | 111003
            | 111006
            | 112002 => plane == 1,
            103007 | 103008 | 104002 | 104004 | 106004 | 106009 | 108005 | 111007 | 112003 => {
                plane == 2
            }
            112004 => plane == 3,
            112001 => true,
            _ => false,
        }
    }
    pub(crate) fn early(self, plane: u8) -> bool {
        matches!(
            (self.effect.0, plane),
            (106001, 2) | (106002, 3) | (106007, 2 | 3)
        )
    }
}

/// GridFightBonfireEventOption 中珠珠鱼三种临摹标准，按显示顺序排列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum Portrait {
    Stars,
    Cost,
    Equipment,
}

/// 茶歇的可见选项。复制按场上角色定义编号，委托按 GridFightPrayQuest.ID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum TeaOption {
    Event,
    Heal,
    Copy { basis: Portrait, role: u32 },
    Contract(ContractId),
    Emblem,
    Recruits,
    Gear,
    Xp,
    Skates,
    Coins,
    Mystery,
    FullHeal,
    Boots,
}

/// 补给组在本局实际发放的角色或替代武装箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyReward {
    Character(crate::Unit),
    Box(crate::EquipmentBoxKind),
}

/// GridFightTreasuryInfo.ID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct TreasuryId(pub u16);
/// 试算货架只展示晶矿品质，领取时使用通用品质池。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct Treasury {
    pub id: TreasuryId,
    pub ores: [crate::CrystalQuality; 7],
}
impl Treasury {
    pub const PRICE: u32 = 1;
    pub(crate) fn draw(id: TreasuryId, draw: crate::effect::Draw<'_>) -> Self {
        use crate::CrystalQuality::*;
        // 借用同位面七矿组合。幸运宝库暂多一枚保底金矿，替换蓝矿。
        let mut ores = [White, White, Blue, Blue, Blue, Blue, Blue];
        if matches!(id.0, 1003 | 1005) {
            ores[6] = Gold;
        }
        if id.0 >= 1004 {
            ores[5] = Gold;
        }
        if draw(2) == 0 {
            ores[1] = Blue;
        }
        if draw(4) == 0 {
            ores[4] = Gold;
        }
        Self { id, ores }
    }
}

mod bubble;
mod contract;
#[cfg(test)]
mod luck_tests;
mod march;
mod tea;
mod welt;
pub use welt::{RobotSupport, Singularity};

/// 菇菇兔强制刷新的剩余轮数和下次刷新的等待时间。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct MarketTimer {
    pub remaining: u8,
    pub next_ms: u32,
}
const REFRESH_MS: u32 = 4000;
const MARKET_DURATION_MS: u32 = 7 * REFRESH_MS;
pub use contract::{Contract, ContractId};

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub active: Option<Companion>,
    pub plane: u8,
    pub protected: bool,
    pub reduction: u8,
    pub lower_stars: bool,
    saved: Vec<CharacterId>,
    market_elapsed: Option<u32>,
    turbulent_bench: Option<usize>,
    turbulent_equipment: bubble::Turbulence,
    singularity: Option<Singularity>,
    pub refunded: bool,
    investment_refreshed: bool,
    pub hole: Option<usize>,
    treasury: Option<Treasury>,
    contract: Option<Contract>,
    menu: Option<tea::Menu>,
    chosen_event: Option<CompanionEffectId>,
    pub(crate) hacked_trotter: bool,
    contract_attempt: Option<u32>,
}
impl State {
    pub(crate) fn leave_node(&mut self) {
        self.market_elapsed = None;
        self.hacked_trotter = false;
        self.menu = None;
        self.treasury = None;
    }
    pub fn init(&mut self, pal: Companion) {
        self.active = Some(pal);
        self.set_plane(1);
    }
    pub fn effect(&self) -> u32 {
        self.active.map_or(0, |c| c.effect.0)
    }
    pub fn set_plane(&mut self, plane: u8) {
        if self.plane == plane {
            return;
        }
        self.plane = plane;
        self.refunded = false;
        self.investment_refreshed = false;
        if self.effect() == 102007 {
            self.protected = false;
        }
    }
    pub(crate) fn spend_refresh_upgrade(&mut self) {
        if self.effect() == 107005 {
            self.investment_refreshed = true;
        }
    }
    pub fn protects(&self) -> bool {
        !self.protected
            && match self.effect() {
                102001..=102003 => u32::from(self.plane) >= self.effect() - 102000,
                102007 => true,
                _ => false,
            }
    }
    pub fn xp(&self) -> u32 {
        u32::from(matches!(
            (self.effect(), self.plane),
            (103002, 2) | (103004, 3)
        ))
    }
    pub fn supply_cost(&self) -> Option<usize> {
        match (self.effect(), self.plane) {
            (109005, 1 | 2) => Some(1),
            (109006, 1) => Some(4),
            (109007, 2) => Some(5),
            _ => None,
        }
    }
    pub fn supply_emblems(&self) -> Option<usize> {
        match (self.effect(), self.plane) {
            (109001, 1) | (109003, 2) => Some(1),
            (109002, 1) => Some(2),
            _ => None,
        }
    }
}
impl RunState {
    /// 仅在宝库待领取时展示品质。整组刷新后原预览失效。
    pub fn treasury(&self) -> Option<Treasury> {
        self.companion.treasury
    }
    pub(crate) fn can_refresh_treasury(&self) -> bool {
        self.treasury().is_some() && self.coins() >= Treasury::PRICE
    }
    pub(crate) fn refresh_treasury(&mut self, draw: crate::effect::Draw<'_>) {
        let id = self.treasury().expect("checked treasury").id;
        self.pay_checked(Treasury::PRICE);
        self.companion.treasury = Some(Treasury::draw(id, draw));
    }

    /// 本位面菇菇兔的首次投资刷新升档尚未使用。每次试抽都沿用当前状态。
    pub fn investment_refresh_upgrade(&self) -> bool {
        self.companion.effect() == 107005 && !self.companion.investment_refreshed
    }

    pub(crate) fn investment_refresh_quality(
        &self,
        base: crate::environment::InvestmentQuality,
    ) -> crate::environment::InvestmentQuality {
        if self.investment_refresh_upgrade() {
            base.promoted()
        } else {
            base
        }
    }

    pub fn black_hole_slot(&self) -> Option<usize> {
        self.companion.hole
    }

    // BV1Wzyyz8EDt 00:25–00:49。105007 的五次入场和星级取自录像。
    // 105006 暂借用相同节点，降低部分奖励。两档按实际费用等权抽取。
    fn mechanical_support(&mut self, key: NodeId, draw: &mut impl FnMut(usize) -> usize) {
        let high = match self.companion.effect() {
            105006 => false,
            105007 => true,
            _ => return,
        };
        let (cost, stars, count) = match key {
            NodeId(1, 4) => (2, if high { 2 } else { 1 }, 1),
            NodeId(1, 7) => (1, 1, if high { 4 } else { 2 }),
            NodeId(2, 2) if !high => (2, 2, 1),
            NodeId(2, 2) | NodeId(3, 2) => (5, 1, 1),
            NodeId(3, 6) => (5, if high { 2 } else { 1 }, 1),
            _ => return,
        };
        // 同一次支援只抽一个角色，逐张发放以保留自动合成。
        let character = crate::sampling::pick(self.recruitable(cost, stars), draw)
            .expect("S2 support tier has eligible characters");
        for _ in 0..count {
            self.grant_reward_unit(crate::Unit { character, stars });
        }
    }
    pub(crate) fn enter_companion(
        &mut self,
        node: RouteNode,
        draw: &mut impl FnMut(usize) -> usize,
    ) {
        self.companion.treasury = match (self.companion.effect(), node.key) {
            (id @ (112005 | 112007), NodeId(2, 6)) | (id @ (112006 | 112008), NodeId(3, 6)) => {
                Some(Treasury::draw(TreasuryId((id - 111003) as u16), draw))
            }
            _ => None,
        };
        self.companion.prepare_tea(node.key, draw);
        // 11100301 与实战 BV18UsJ6BEUa。当前每场生成一个波次，暂按 20% 同时替换所有普通小怪。
        self.companion.hacked_trotter = matches!(node.kind, NodeKind::Battle | NodeKind::Encounter)
            && self.chosen_tea_event() == Some(CompanionEffectId(111003))
            && draw(5) == 0;
        self.move_turbulence(draw);
        self.mechanical_support(node.key, draw);
        self.companion.market_elapsed = matches!(
            (self.companion.effect(), node.key),
            (107002, NodeId(1, 8)) | (107003, NodeId(2, 6)) | (107004, NodeId(3, 6))
        )
        .then_some(0);
        if node.kind == NodeKind::Reward {
            for role in std::mem::take(&mut self.companion.saved) {
                self.grant_reward_character(role);
            }
        }
        self.check_contract(true);
    }

    /// 市场混乱期间只能等待自动刷新，仍可购买、锁店。计时结束后恢复手刷。
    pub fn market_refreshes(&self) -> Option<MarketTimer> {
        self.companion.market_elapsed.map(|elapsed| MarketTimer {
            remaining: ((MARKET_DURATION_MS - elapsed).div_ceil(REFRESH_MS)) as u8,
            next_ms: REFRESH_MS - elapsed % REFRESH_MS,
        })
    }

    pub(crate) fn market_timer(&mut self, ms: u32, draw: crate::effect::Draw<'_>) -> u8 {
        let Some(before) = self.companion.market_elapsed else {
            return 0;
        };
        let end = before.saturating_add(ms).min(MARKET_DURATION_MS);
        self.companion.market_elapsed = (end < MARKET_DURATION_MS).then_some(end);
        let n = end / REFRESH_MS - before / REFRESH_MS;
        for _ in 0..n {
            self.set_shop_locked(false);
            self.auto_refresh_shop(&mut *draw);
        }
        n as u8
    }
    // 三种题目独立选择。暂以场格顺序打破平手，允许同一角色同时入选。
    fn portraits(&self) -> Vec<TeaOption> {
        let mut best = [None; 3];
        for id in self
            .board
            .fielded_units()
            .filter(|&id| !self.is_summoned(id))
        {
            let unit = self.unit(id);
            let Some(role) = self.catalog().s2_role(unit.character) else {
                continue;
            };
            let scores = [
                usize::from(unit.stars),
                usize::from(self.actual_cost(unit.character).number()),
                self.equipment()
                    .iter()
                    .filter(|piece| piece.worn_by(id))
                    .count()
                    .max(self.suit_equipment(id).map_or(0, |_| 3)),
            ];
            for (winner, score) in best.iter_mut().zip(scores) {
                if winner.is_none_or(|(old, _)| score > old) {
                    *winner = Some((score, role));
                }
            }
        }
        [Portrait::Stars, Portrait::Cost, Portrait::Equipment]
            .into_iter()
            .zip(best)
            .filter_map(|(basis, entry)| entry.map(|(_, role)| TeaOption::Copy { basis, role }))
            .collect()
    }

    /// 选择伙伴专属事件后记录其效果编号。选择恢复生命或其他独立选项时返回 None。
    pub fn chosen_tea_event(&self) -> Option<CompanionEffectId> {
        self.companion.chosen_event
    }

    /// 当前伙伴对应的茶歇候选。可领取时机由 RouteProgress::tea_due 决定。
    pub fn tea_options(&self) -> Vec<TeaOption> {
        use TeaOption::*;
        if self.treasury().is_some() {
            return Vec::new();
        }
        if let Some(menu) = self.companion.menu {
            let mut options = menu.options.to_vec();
            if self.tea_mimic().is_none() {
                options.push(Heal);
            }
            return options;
        }
        let mut options = match self.companion.effect() {
            112001 => self.portraits(),
            _ => vec![Event],
        };
        options.push(Heal);
        options
    }
    pub(crate) fn tea_event(&mut self, option: TeaOption, draw: &mut impl FnMut(usize) -> usize) {
        use TeaOption::*;
        let option = if option == Mystery {
            [Emblem, Recruits, Gear, Xp][draw(4)]
        } else {
            option
        };
        self.companion.chosen_event = match option {
            Event => self
                .tea_mimic()
                .or_else(|| self.companion.active.map(|pal| pal.effect)),
            _ => None,
        };
        let mut cost = 0;
        match option {
            Mystery => unreachable!("resolved hidden coffee"),
            Heal | FullHeal => {
                self.health.current =
                    (self
                        .health
                        .current
                        .saturating_add(if option == Heal { 20 } else { 99 }))
                    .min(self.health.maximum)
            }
            Copy { role, .. } => self.grant_reward_character(
                self.catalog().s2_character(role).expect("visible S2 role"),
            ),
            Contract(id) => {
                self.companion.accept(id);
                self.check_contract(false);
            }
            Emblem => {
                let pool = crate::generated_run_catalog::STAR_EMBLEMS;
                self.grant_equipment(pool[draw(pool.len())]);
                cost = 8;
            }
            Recruits => {
                let tier = if self.companion.menu.is_some_and(|m| m.effect.0 == 104002) {
                    5
                } else {
                    4
                };
                for _ in 0..2 {
                    let roles: Vec<_> = self.recruitable(tier, 1).collect();
                    if !roles.is_empty() {
                        self.grant_reward_character(roles[draw(roles.len())]);
                    }
                }
                cost = u32::from(tier) + 1;
            }
            Gear => {
                let pool = crate::generated_run_catalog::PRIVILEGE_UPGRADES;
                self.grant_equipment(pool[draw(pool.len())].0);
                cost = 4;
            }
            Xp => {
                self.add_shop_xp(20);
                cost = 10;
            }
            Skates => self.grant_equipment(350201),
            Coins => self.credit(5),
            Boots => {
                for _ in 0..3 {
                    self.grant_equipment(47030101);
                }
            }
            Event => match self.companion.effect() {
                102004 => {
                    let n = self.enemy_affixes().map_or(0, <[u32]>::len);
                    if n > 0 {
                        self.remove_companion_affix(draw(n));
                    }
                }
                102005 => self.companion.reduction = 8,
                102006 => self.companion.lower_stars = true,
                103008 => {
                    // 10300801 中文标签给出 S2 角色编号，参数第一项不是角色编号。
                    for (role, stars) in [(122402, 2), (800902, 1), (121302, 1)] {
                        let character = self.catalog().s2_character(role).expect("S2 trio role");
                        self.grant_reward_unit(crate::Unit { character, stars });
                    }
                }
                103006 | 103007 => {
                    self.companion.saved = self
                        .board
                        .fielded_units()
                        .chain(self.bench().iter().filter_map(|b| b.and_then(|v| v.unit())))
                        .filter(|&id| !self.is_summoned(id))
                        .map(|id| self.unit(id).character)
                        .collect();
                }
                112002..=112004 => {
                    let (item, n) = match self.companion.effect() {
                        112002 => (Consumable::InternProjector, 3),
                        112003 => (Consumable::EmployeeProjector, 2),
                        _ => (Consumable::PerfectProjector, 1),
                    };
                    for _ in 0..n {
                        self.grant_consumable(item);
                    }
                }
                _ => {}
            },
        }
        if cost > 0 {
            self.spend_health(cost);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::{Operation, RunSession};

    fn fixture(effect: u32) -> RunState {
        // 使用无开局奖励、无占位的伙伴和固定环境，避免测试继承其他变体的 NPC。
        let (mut g, index) = (0..10000)
            .find_map(|seed| {
                let game = RunSession::new(seed);
                if !matches!(game.companion().effect.0, 103002 | 103004) {
                    return None;
                }
                let crate::simulation::View::Environments { options, .. } = game.decision().1
                else {
                    return None;
                };
                let i = options.iter().position(|id| id.number() == 135)?;
                Some((game, i))
            })
            .unwrap();
        g.submit(g.decision().0, Operation::Choose(index)).unwrap();
        let mut run = g.game().unwrap().run().clone();
        run.companion = State::default();
        run.companion.init(Companion {
            id: CompanionId(((effect - 100000) / 1000) as u8),
            effect: CompanionEffectId(effect),
        });
        run
    }

    #[test]
    fn portraits_rank_all_slots_and_keep_distinct_prompts_on_ties() {
        use crate::{Position, Unit};
        use TeaOption::Copy;
        let mut run = fixture(112001);
        run.set_shop_progress(9, 0);
        for i in 0..run.field().len() {
            if run.field()[i].is_some() {
                run.set_position(Position::Field(i), None).unwrap();
            }
        }
        for (i, (role, stars)) in [(100402, 1), (131002, 2), (110702, 1), (131502, 1)]
            .into_iter()
            .enumerate()
        {
            let character = run.catalog().s2_character(role).unwrap();
            let unit = run.insert_unit(Unit { character, stars });
            run.set_position(Position::Field(i), Some(unit)).unwrap();
            if i == 0 {
                assert_eq!(run.portraits().len(), 3);
                assert!(
                    run.portraits()
                        .iter()
                        .all(|o| matches!(o, Copy { role: 100402, .. }))
                );
            }
            if i == 3 {
                let piece = run.add_equipment(350201);
                assert!(run.equip_from_bag(piece, unit));
            }
        }
        let choices = run.tea_options();
        assert_eq!(
            choices,
            [
                Copy {
                    basis: Portrait::Stars,
                    role: 131002
                },
                Copy {
                    basis: Portrait::Cost,
                    role: 110702
                },
                Copy {
                    basis: Portrait::Equipment,
                    role: 131502
                },
                TeaOption::Heal
            ]
        );
        let count = run.units().count();
        run.tea_event(choices[1], &mut |_| 0);
        assert_eq!(run.units().count(), count + 1);
    }
    #[test]
    fn support_can_draw_every_eligible_character_once_per_delivery() {
        for (effect, node, cost, stars, count) in [
            (105006, NodeId(1, 4), 2, 1, 1),
            (105006, NodeId(1, 7), 1, 1, 2),
            (105006, NodeId(2, 2), 2, 2, 1),
            (105006, NodeId(3, 2), 5, 1, 1),
            (105006, NodeId(3, 6), 5, 1, 1),
            (105007, NodeId(1, 4), 2, 2, 1),
            (105007, NodeId(1, 7), 1, 1, 4),
            (105007, NodeId(2, 2), 5, 1, 1),
            (105007, NodeId(3, 2), 5, 1, 1),
            (105007, NodeId(3, 6), 5, 2, 1),
        ] {
            let base = fixture(effect);
            let roles: Vec<_> = base.characters_at_cost(cost).collect();
            for (index, &character) in roles.iter().enumerate() {
                let mut run = base.clone();
                let copies = |state: &RunState| {
                    state
                        .units()
                        .filter(|(_, u)| u.character == character)
                        .map(|(_, u)| u.copies())
                        .sum::<u32>()
                };
                let mut draws = 0;
                run.mechanical_support(node, &mut |n| {
                    assert_eq!(n, roles.len());
                    draws += 1;
                    index
                });
                assert_eq!(draws, 1);
                assert_eq!(
                    copies(&run) - copies(&base),
                    count * crate::Unit { character, stars }.copies()
                );
            }
        }
    }
    #[test]
    fn support_matches_recorded_nodes_and_sends_four_separate_copies() {
        for high in [false, true] {
            let mut run = fixture(if high { 105007 } else { 105006 });
            let value = |run: &RunState| {
                run.units()
                    .map(|(_, unit)| {
                        unit.copies() * u32::from(run.actual_cost(unit.character).number())
                    })
                    .sum::<u32>()
            };
            let mut changes = Vec::new();
            for node in crate::route::ROUTE {
                let before = value(&run);
                run.mechanical_support(node.key, &mut |n| n - 1);
                let delta = value(&run) - before;
                if delta > 0 {
                    changes.push((node.key, delta));
                }
                if high && node.key == NodeId(1, 7) {
                    let role = run.catalog().s2_character(150302).unwrap();
                    assert!(
                        run.units()
                            .any(|(_, unit)| unit.character == role && unit.stars == 2)
                    );
                }
            }
            let amounts = if high {
                [6, 4, 5, 5, 15]
            } else {
                [2, 2, 6, 5, 5]
            };
            assert_eq!(
                changes,
                [(1, 4), (1, 7), (2, 2), (3, 2), (3, 6)]
                    .map(|(a, b)| NodeId(a, b))
                    .into_iter()
                    .zip(amounts)
                    .collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn trio_uses_role_tags_and_correct_stars() {
        let mut run = fixture(103008);
        let copies = |run: &RunState| {
            [122402, 800902, 121302].map(|id| {
                run.units()
                    .filter(|(_, u)| run.catalog().s2_role(u.character) == Some(id))
                    .map(|(_, u)| u.copies())
                    .sum::<u32>()
            })
        };
        let [a, b, c] = copies(&run);
        run.tea_event(TeaOption::Event, &mut |_| 0);
        assert_eq!(copies(&run), [a + 3, b + 1, c + 1]);
    }
    #[test]
    fn protection_once_per_game_or_plane() {
        for (effect, plane) in [(102001, 1), (102002, 2), (102003, 3), (102007, 1)] {
            let mut state = fixture(effect).companion;
            assert_eq!(state.protects(), plane == 1);
            state.set_plane(plane);
            assert!(state.protects());
            state.protected = true;
            assert!(!state.protects());
            state.set_plane(plane);
            assert!(!state.protects());
            if plane < 3 {
                state.set_plane(plane + 1);
                assert_eq!(state.protects(), effect == 102007);
            }
        }
    }
    #[test]
    fn xp_bonus_only_for_purchases_in_target_plane() {
        let mut run = fixture(103002);
        run.set_coins(100);
        run.set_shop_progress(6, 0);
        let mut other = run.clone();
        run.companion.set_plane(2);
        assert_eq!(
            run.buy_shop_xp().unwrap().1,
            other.buy_shop_xp().unwrap().1 + 1
        );
        run.companion.set_plane(3);
        assert_eq!(run.companion.xp(), 0);
    }
    #[test]
    fn contract_tracks_paid_and_free_manual_rolls_once() {
        let mut run = fixture(108001);
        run.companion.accept(ContractId(10800105));
        run.set_coins(100);
        run.refresh_shop(|_| 0);
        assert_eq!(run.companion_contract().unwrap().progress, 0);
        for _ in 0..10 {
            run.buy_shop_refresh_at(0, |_| 0).unwrap();
        }
        let before = run.coins();
        run.check_contract(false);
        run.check_contract(false);
        assert_eq!(run.coins(), before + 8);
        assert!(run.companion_contract().unwrap().complete);
    }
    #[test]
    fn coffee_gear_pays_the_crossed_insurance_threshold_once() {
        use crate::{
            InvestmentId,
            effect::{Effect, Trigger},
            simulation::s2_fixture,
        };
        for (effect, index) in [(104001, 7), (104002, 14)] {
            let mut run = s2_fixture();
            run.companion
                .init(CompanionRoll::fixture(effect).select(false));
            run.enter_companion(crate::route::ROUTE[index], &mut |n| {
                if n == 5 { 2 } else { 0 }
            });
            assert!(run.tea_options().contains(&TeaOption::Gear));
            run.bind_effects(
                InvestmentId::from_id(130501).unwrap().into(),
                &[Effect::On(Trigger::HealthLoss {
                    every: 20,
                    gold: 5,
                    items: 1,
                })],
            );
            run.spend_health(16);
            assert_eq!(run.coins(), 0);
            run.tea_event(TeaOption::Gear, &mut |_| 0);
            run.resolve_shop_rewards(|_| 0);
            assert_eq!(run.health.current, 80);
            assert_eq!(run.coins(), 5);
            assert_eq!(run.equipment().len(), 2);
            assert_eq!(run.effects.loss_gold(19), 0);
            run.resolve_shop_rewards(|_| panic!());
            assert_eq!(run.coins(), 5);
        }
    }

    #[test]
    fn hole_replaces_exactly_one_purchase() {
        for effect in [105003, 105004] {
            let mut run = fixture(effect);
            run.set_coins(100);
            run.refresh_shop(|_| 0);
            let i = run.black_hole_slot().unwrap();
            let cost = run
                .actual_cost(run.shop_unit(i).unwrap().character)
                .number();
            run.buy_shop_offer_with(i, |_| 0).unwrap();
            assert_eq!(
                run.actual_cost(run.shop_unit(i).unwrap().character)
                    .number(),
                if effect == 105003 { cost } else { 3 }
            );
            assert_eq!(run.black_hole_slot(), None);
        }
    }
    #[test]
    fn automatic_second_purchase_consumes_the_hole_only_when_its_slot_was_bought() {
        use crate::{Position, Unit, simulation::s2_fixture};

        for (effect, hole, clicked) in [(105003, 0, 1), (105004, 1, 0), (105003, 2, 0)] {
            let mut run = s2_fixture();
            run.companion
                .init(CompanionRoll::fixture(effect).select(false));
            run.companion.set_plane(1);
            let target = run.catalog().character_id(2, 0);
            let first = run.insert_unit(Unit {
                character: target,
                stars: 1,
            });
            run.set_position(Position::Field(0), Some(first)).unwrap();
            for i in 0..run.bench().len() {
                let unit = run.insert_unit(Unit {
                    character: run.catalog().character_id(1, i),
                    stars: 1,
                });
                run.set_position(Position::Bench(i), Some(unit)).unwrap();
            }
            for i in 0..3 {
                run.set_offer(i, Some(target));
            }
            run.companion.hole = Some(hole);
            run.set_coins(3);
            let stock = run.card_pool().unwrap().remaining(target);
            assert_eq!(
                run.buy_shop_offer_with(clicked, |_| panic!()),
                Err(crate::PurchaseError::InsufficientCoins)
            );
            assert_eq!(run.black_hole_slot(), Some(hole));
            assert_eq!(run.card_pool().unwrap().remaining(target), stock);
            assert_eq!(run.coins(), 3);
            assert_eq!(&run.offers()[..3], &[Some(target); 3]);
            run.set_coins(4);
            let mut draws = 0;
            run.buy_shop_offer_with(clicked, |_| {
                draws += 1;
                0
            })
            .unwrap();
            assert_eq!(run.coins(), 0);
            assert_eq!(run.unit(first).stars, 2);
            assert_eq!(run.offers()[clicked], None);
            assert_eq!(run.black_hole_slot(), (hole == 2).then_some(2));
            assert_eq!(draws, usize::from(hole != 2));
            let replacement = run.shop_unit(hole).unwrap();
            assert_eq!(replacement.stars, 1);
            let cost = run.actual_cost(replacement.character).number();
            assert_eq!(cost, if effect == 105004 { 3 } else { 2 });
            assert_eq!(run.offers()[2], Some(target));
        }
    }

    #[test]
    fn market_rolls_only_seven_times_at_its_reward_node() {
        let mut run = fixture(107002);
        let node = crate::route::ROUTE[7];
        run.enter_companion(node, &mut |_| 0);
        assert_eq!(run.market_timer(3999, &mut |_| 0), 0);
        assert_eq!(
            run.market_refreshes(),
            Some(MarketTimer {
                remaining: 7,
                next_ms: 1
            })
        );
        run.set_coins(11);
        assert_eq!(
            run.buy_shop_refresh(|_| panic!()),
            Err(crate::PurchaseError::ShopBlocked)
        );
        assert!(run.preview_shop_refresh(0).is_err());
        assert_eq!(run.market_timer(1, &mut |_| 0), 1);
        assert_eq!(
            run.market_refreshes(),
            Some(MarketTimer {
                remaining: 6,
                next_ms: 4000
            })
        );
        assert_eq!(run.market_timer(u32::MAX, &mut |_| 0), 6);
        assert_eq!(run.market_refreshes(), None);
        assert_eq!(run.market_timer(4000, &mut |_| 0), 0);
        assert_eq!(run.coins(), 11);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.coins(), 9);
        run.enter_companion(crate::route::ROUTE[8], &mut |_| 0);
        assert_eq!(run.market_refreshes(), None);
    }
    #[test]
    fn hidden_coffee_preserves_last_hp_and_uses_visible_recipe() {
        let mut run = fixture(104001);
        run.health.current = 4;
        let mut visible = run.clone();
        run.tea_event(TeaOption::Mystery, &mut |_| 0);
        visible.tea_event(TeaOption::Emblem, &mut |_| 0);
        assert_eq!(run.health.current, 1);
        assert_eq!(run.equipment(), visible.equipment());
        assert_eq!(run.cumulative_health_loss, 3);
    }
    #[test]
    fn treasury_refresh_requires_a_coin_and_keeps_its_kind() {
        let mut run = fixture(112007);
        run.enter_companion(crate::route::ROUTE[14], &mut |_| 0);
        let first = run.treasury().unwrap();
        assert_eq!(first.id, TreasuryId(1004));
        assert!(run.tea_options().is_empty());
        run.set_coins(1);
        run.refresh_treasury(&mut |n| n - 1);
        assert_eq!(run.coins(), 0);
        assert!(!run.can_refresh_treasury());
        assert_ne!(first.ores, run.treasury().unwrap().ores);
        assert_eq!(run.treasury().unwrap().id, first.id);
    }
    #[test]
    fn fishing_gifts_and_affix_removal() {
        let mut run = fixture(102004);
        let n = run.enemy_affixes().unwrap().len();
        run.tea_event(TeaOption::Event, &mut |_| 0);
        assert_eq!(run.enemy_affixes().unwrap().len(), n.saturating_sub(1));
        let mut run = fixture(112002);
        let before = run.projector_uses(crate::ProjectorKind::Intern);
        run.tea_event(TeaOption::Event, &mut |_| 0);
        assert_eq!(run.projector_uses(crate::ProjectorKind::Intern), before + 3);
    }
}
