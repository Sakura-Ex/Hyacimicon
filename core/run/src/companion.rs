//! 奇遇伙伴与茶歇。整局开局时通过 [`crate::simulation::RunSession::companion`] 取得伙伴与效果。
//! 确认环境后，从 [`RunState::companion`] 查询当前的委托、茶歇和商店进度。
//!
//! ```
//! use run_core::simulation::{RunSession, Operation};
//! let mut game = RunSession::new(42);
//! let pal = game.companion();
//! game.submit(game.decision().0, Operation::Refresh).unwrap();
//! assert_eq!(game.companion(), pal);
//! ```
use crate::{
    CharacterId, RunState,
    items::Consumable,
    route::{NodeId, NodeKind, RouteNode},
};

/// 伙伴形象编号。同一形象可能对应多种局内效果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionId(pub u8);
/// 本局抽中的 `GridFightPetPalEff` 效果编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionEffectId(pub u32);
/// 开局确定的奇遇伙伴及其生效变体。刷新环境候选时保留这次抽取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Companion {
    /// 伙伴形象，用于区分不同伙伴。
    pub id: CompanionId,
    /// 本次生效的规则编号，含抽中的加强版。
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
    /// 按上阵角色星级最高者临摹。
    Stars,
    /// 按上阵角色实际费用最高者临摹。
    Cost,
    /// 按穿戴件数最多者临摹，套装按三件比较。
    Equipment,
}

/// 茶歇的可见选项。复制按场上角色定义编号，委托按 GridFightPrayQuest.ID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum TeaOption {
    /// 触发当前伙伴事件或本轮模仿的事件。
    Event,
    /// 恢复 20 点生命，最多恢复至当前上限。
    Heal,
    /// 按已展示的临摹结果发放同名一星角色。
    Copy {
        /// 本选项采用的临摹标准。同一角色可符合多个标准。
        basis: Portrait,
        /// 临摹目标的 S2 角色编号。
        role: u32,
    },
    /// 接取不死狼发布的指定委托。
    Contract(ContractId),
    /// 抽取一枚星徽。
    Emblem,
    /// 按本次茶歇的费用档尝试招募两名角色。
    Recruits,
    /// 从可升为特权版的装备中抽取一件。
    Gear,
    /// 获得 20 点商店经验，按当前等级上限结算。
    Xp,
    /// 领取一件编号为 `350201` 的装备。
    Skates,
    /// 直接获得 5 金币。
    Coins,
    /// 确认时等权抽取星徽、招募、装备或商店经验之一。
    Mystery,
    /// 按当前试算恢复 99 点生命，最多恢复至当前上限。
    FullHeal,
    /// 领取三件编号为 `47030101` 的装备。
    Boots,
}

/// 补给组在本局实际发放的角色或替代武装箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyReward {
    /// 按给定角色和星级发放补给。
    Character(crate::Unit),
    /// 用指定类别的箱子替代原角色奖励。
    Box(crate::items::EquipmentBoxKind),
}

/// GridFightTreasuryInfo.ID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct TreasuryId(pub u16);
/// 试算货架只展示晶矿品质，领取时使用通用品质池。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct Treasury {
    /// 当前宝库配置编号，整组刷新时沿用。
    pub id: TreasuryId,
    /// 七个位置当前展示的晶矿品质，刷新后需重新读取。
    pub ores: [crate::items::CrystalQuality; 7],
}
impl Treasury {
    /// 整组刷新一次所需的金币。
    pub const PRICE: u32 = 1;
    pub(crate) fn draw(id: TreasuryId, draw: crate::effect::Draw<'_>) -> Self {
        use crate::items::CrystalQuality::*;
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
#[cfg(test)]
mod march_tests;
mod tea;
mod welt;
pub use welt::{RobotSupport, Singularity};

/// 菇菇兔强制刷新的剩余轮数和下次刷新的等待时间。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct MarketTimer {
    /// 尚待触发的自动刷新次数。
    pub remaining: u8,
    /// 距离下一次强制刷新的毫秒数。
    pub next_ms: u32,
}
const REFRESH_MS: u32 = 4000;
const MARKET_DURATION_MS: u32 = 7 * REFRESH_MS;
pub use contract::{Contract, ContractId};

/// 随当前局面保存的伙伴进度。可查询茶歇、委托、强制刷新和专属道具等已揭示状态。
#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) active: Option<Companion>,
    pub(crate) plane: u8,
    pub(crate) protected: bool,
    pub(crate) reduction: u8,
    pub(crate) lower_stars: bool,
    saved: Vec<CharacterId>,
    market_elapsed: Option<u32>,
    turbulent_bench: Option<usize>,
    turbulent_equipment: bubble::Turbulence,
    singularity: Option<Singularity>,
    pub(crate) refunded: bool,
    investment_refreshed: bool,
    pub(crate) hole: Option<usize>,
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
    pub(crate) fn init(&mut self, pal: Companion) {
        self.active = Some(pal);
        self.set_plane(1);
    }
    pub(crate) fn effect(&self) -> u32 {
        self.active.map_or(0, |c| c.effect.0)
    }
    pub(crate) fn set_plane(&mut self, plane: u8) {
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
    pub(crate) fn protects(&self) -> bool {
        !self.protected
            && match self.effect() {
                102001..=102003 => u32::from(self.plane) >= self.effect() - 102000,
                102007 => true,
                _ => false,
            }
    }
    pub(crate) fn xp(&self) -> u32 {
        u32::from(matches!(
            (self.effect(), self.plane),
            (103002, 2) | (103004, 3)
        ))
    }
    pub(crate) fn supply_cost(&self) -> Option<usize> {
        match (self.effect(), self.plane) {
            (109005, 1 | 2) => Some(1),
            (109006, 1) => Some(4),
            (109007, 2) => Some(5),
            _ => None,
        }
    }
    pub(crate) fn supply_emblems(&self) -> Option<usize> {
        match (self.effect(), self.plane) {
            (109001, 1) | (109003, 2) => Some(1),
            (109002, 1) => Some(2),
            _ => None,
        }
    }

    /// 仅在宝库待领取时展示品质。整组刷新后原预览失效。
    pub fn treasury(&self) -> Option<Treasury> {
        self.treasury
    }

    /// 本位面菇菇兔的首次投资刷新升档尚未使用。每次试抽都沿用当前状态。
    pub fn investment_refresh_upgrade(&self) -> bool {
        self.effect() == 107005 && !self.investment_refreshed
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

    /// 返回人才黑洞当前标记的零基商店货位。买走该格或重新发牌后需再查询。
    pub fn black_hole_slot(&self) -> Option<usize> {
        self.hole
    }

    /// 市场混乱期间只能等待自动刷新，仍可购买、锁店。计时结束后恢复手刷。
    pub fn market_refreshes(&self) -> Option<MarketTimer> {
        self.market_elapsed.map(|elapsed| MarketTimer {
            remaining: ((MARKET_DURATION_MS - elapsed).div_ceil(REFRESH_MS)) as u8,
            next_ms: REFRESH_MS - elapsed % REFRESH_MS,
        })
    }

    /// 选择伙伴专属事件后记录其效果编号。选择恢复生命或其他独立选项时返回 None。
    pub fn chosen_tea_event(&self) -> Option<CompanionEffectId> {
        self.chosen_event
    }

    /// 11100101 的强力光环暂按 GridFightSpotLight.EnemyDiffLvAdd 非零识别。
    pub(crate) fn hacked_spotlights(&self) -> bool {
        self.chosen_tea_event() == Some(crate::companion::CompanionEffectId(111001))
    }
}
impl RunState {
    pub(crate) fn can_refresh_treasury(&self) -> bool {
        self.companion.treasury().is_some() && self.economy.coins() >= Treasury::PRICE
    }
    pub(crate) fn refresh_treasury(&mut self, draw: crate::effect::Draw<'_>) {
        let id = self.companion.treasury().expect("checked treasury").id;
        self.pay_checked(Treasury::PRICE);
        self.companion.treasury = Some(Treasury::draw(id, draw));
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
            && self.companion.chosen_tea_event() == Some(CompanionEffectId(111003))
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
                self.items
                    .equipment()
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

    /// 当前伙伴对应的茶歇候选。可领取时机由 RouteProgress::tea_due 决定。
    pub fn tea_options(&self) -> Vec<TeaOption> {
        use TeaOption::*;
        if self.companion.treasury().is_some() {
            return Vec::new();
        }
        if let Some(menu) = self.companion.menu {
            let mut options = menu.options.to_vec();
            if self.companion.tea_mimic().is_none() {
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
                .companion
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
            Coins => self.economy.credit(5),
            Boots => {
                for _ in 0..3 {
                    self.grant_equipment(47030101);
                }
            }
            Event => match self.companion.effect() {
                102004 => {
                    let n = self.enemy_affixes().map_or(0, <[u32]>::len);
                    if n > 0
                        && let Some(env) = &mut self.environment
                    {
                        env.remove_companion_affix(draw(n));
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
                        .chain(
                            self.board
                                .bench()
                                .iter()
                                .filter_map(|b| b.and_then(|v| v.unit())),
                        )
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
            let loss = self.health.lose_outside_battle(cost);
            let claim = self.record_health_loss(loss, self.health.current);
            self.economy.credit(claim);
            self.apply_loss_rewards(loss, draw);
        }
    }
}

#[cfg(test)]
mod tests;
