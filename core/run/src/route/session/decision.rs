//! 每次只接受当前局面的一次输入。候选由调用方给出，局内只保留已展示的这一组。
mod draw;
mod encounter;
mod menus;
mod preparation;
mod preview;
mod spotlight;
#[cfg(test)]
mod tests;

pub use draw::InvestmentDrawError;
pub use encounter::EncounterPool;
pub use menus::{Offer, Reroll};
pub use preparation::{AhaAction, GearAction, LineupAction, ShopAction};

use super::{
    AttemptId, BattleReport, BattleStart, CrystalDrop, CrystalId, FinishNodeError,
    GrantedCrystalReward, InvestmentChoiceError, MatchSession, NodeResult, NodeSettlement,
    Position, PositionError, RouteStage, StartBattleError, SupplyOption, TakeSupplyError,
    WrongRouteStage,
};
use crate::{
    CharacterId, UnitId,
    environment::InvestmentRequirements,
    items::{CrystalQuality, InvestmentCrystal},
    route::InvestmentId,
    shop::{BuyXpError, PurchaseError},
    spotlight::{SpotlightError, SpotlightMode, SpotlightOption},
};
use menus::Menu;
use std::sync::atomic::{AtomicU64, Ordering};

/// 本次输入的局面编号。成功后换号，拒绝后可用原号重试。复制局面会分配独立编号。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DecisionId {
    owner: u64,
    step: u64,
}

impl DecisionId {
    fn initial() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            owner: NEXT.fetch_add(1, Ordering::Relaxed),
            step: 0,
        }
    }
}

impl std::fmt::Debug for DecisionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("DecisionId").field(&self.step).finish()
    }
}

/// 按显示顺序保留一组补给。复制局面时共享同一份只读候选。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyGroup {
    /// 角色奖励包含实际星级。绷带猫替换时使用这里的武装箱。
    pub primary: crate::companion::SupplyReward,
    /// 原始货位角色，供底层回放使用。
    pub character: CharacterId,
    /// 本组随角色或替代箱一同发放的装备定义编号，按原始顺序保存。
    pub equipment: Box<[u32]>,
}

impl SupplyGroup {
    fn option(&self) -> SupplyOption<'_> {
        SupplyOption {
            character: self.character,
            equipment: &self.equipment,
        }
    }
}

/// 当前需要的输入。已展示的候选、已签发的战斗和待补充的掉落会保留到成功提交。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision<'a> {
    /// 合成三星或战败触发额外重选。先展示光环候选，确认后恢复备战。
    NeedSpotlightReselection(crate::effect::EffectHandle),
    /// 遭遇的两个可选难度，从左至右升序。整组最多刷新一次。
    Encounters {
        /// 从左至右两档实际遭遇难度。
        options: [u8; 2],
        /// 本轮允许的难度组合，用于核对整组替换。
        pool: EncounterPool,
        /// 账号是否还有本轮整组刷新权限。
        refresh_available: bool,
    },
    /// 光环选择。used 为本轮两格合计刷新次数（含免费），price 为下一次刷新的金币价格。
    Spotlights {
        /// 本次是新选光环还是替换已有记录。
        mode: SpotlightMode,
        /// 两格可见光环，按显示顺序排列。
        options: [SpotlightOption; 2],
        /// 本轮两格已累计刷新次数，包含免费次数。
        used: u32,
        /// 下一次单格刷新实际需要支付的金币。
        price: u32,
    },
    /// 已保存待选的备战视图。只开放标出的操作和返回原选择。
    ChoicePreparation {
        /// 是否允许在当前受限备战阶段交换站位。
        can_move: bool,
        /// 是否允许暂存选择期间开启晶矿。
        can_open_crystal: bool,
    },
    /// 选择招聘对象，达到五人档后每次招聘可以刷新一次。
    Chimeras(crate::traits::Recruitment),
    /// 千星宝库。可刷新一次，整组领取后返回原节点。
    ChamberTreasury(crate::traits::ChamberVault),
    /// 银狼 LV.999 的当前星级。按升星顺序逐轮确认。
    SilverWolf {
        /// 正在补选控制台改件的星级。
        star: u8,
        /// 此星级可选的两个控制台改件。
        options: [crate::traits::ConsoleId; 2],
    },
    /// 克拉拉首轮三选一，后续通常有四项。标价由改装表提供。
    Svarog(&'a [crate::board::EnhancementId]),
    /// 阿哈大悦的四种简易装备。
    AhaTemplates([u32; 4]),
    /// 直接提交备战操作，必选项处理完毕后可开战或按节点改走其他入口。
    Preparation,
    /// 常规选择的可用刷新次数由调用方提供。fixed_refreshes 是追加投资解锁后的逐格上限。
    NeedInvestments {
        /// 当前位面，从 1 起算，用于过滤投资池。
        plane: u8,
        /// 环境规定的逐格品质和刷新加成。`None` 时沿用通常的候选规则。
        requirements: Option<InvestmentRequirements>,
        /// 追加投资由路线指定的三格额度。`None` 时由本轮候选规则提供。
        fixed_refreshes: Option<[u8; 3]>,
    },
    /// 独家代言的三件进阶装备，使用 [Action::Choose] 确认。
    Endorsement {
        /// 从左至右的进阶装备定义编号。
        options: [u32; 3],
    },
    /// 已为目标抽出的四件推荐装备，选择后消耗一枚好运令牌。
    LuckyToken {
        /// 本次推荐装备所依据的角色实例。
        unit: UnitId,
        /// 本轮可领取的四件装备定义编号。
        options: [u32; 4],
    },
    /// 已展示的投资三选一，刷新时整组替换。
    Investments {
        /// 按展示顺序保存的三项投资。
        options: [InvestmentId; 3],
        /// 本轮剩余的整组刷新次数。
        refreshes: u8,
    },
    /// 已知每格的独立刷新次数，数组按显示顺序返回。
    InvestmentSlots {
        /// 当前每格的投资，单格重抽后其余位置保持原值。
        options: [InvestmentId; 3],
        /// 三格各自剩余的可用刷新次数。
        refreshes: [u8; 3],
    },
    /// 路线正在等待外部提供本次可见的整组补给候选。
    NeedSupply {
        /// 每组要求的装备件数，`None` 时没有额外的固定件数要求。
        equipment_per_group: Option<usize>,
    },
    /// 已展开且无需再处理整组刷新的补给，按零基下标领取。
    Supply(&'a [SupplyGroup]),
    /// 已确认可整组刷新一次，成功后回到普通补给选择。
    RefreshableSupply(&'a [SupplyGroup]),
    /// 等待补交指定品质的投资晶矿内容。
    InvestmentCrystal(InvestmentCrystal),
    /// 等待补交已触发的战利品，每次提交一枚晶矿。
    Loot {
        /// 本批还需提交的晶矿枚数。
        remaining: u32,
    },
    /// 等待本次黄晶矿工的稀有判定，普通判定由会话抽取。
    Mining {
        /// 触发本次挖矿请求的母矿品质。
        source: CrystalQuality,
    },
    /// 当前正在进行的战斗尝试。用此编号读取战斗输入或提交战果。
    Battle(AttemptId),
    /// 战斗已暂离，可场内换位后重新进入。
    Paused,
    /// 当前对局已停止接受动作。
    Finished,
}

impl Decision<'_> {
    pub(crate) fn can_return_to_preparation(self) -> bool {
        matches!(
            self,
            Self::Investments { .. }
                | Self::InvestmentSlots { .. }
                | Self::Supply(_)
                | Self::RefreshableSupply(_)
                | Self::Spotlights { .. }
        )
    }

    pub(crate) fn can_open_crystal(self) -> bool {
        matches!(
            self,
            Self::Preparation
                | Self::ChoicePreparation {
                    can_open_crystal: true,
                    ..
                }
                | Self::NeedInvestments { .. }
                | Self::Investments { .. }
                | Self::InvestmentSlots { .. }
                | Self::RefreshableSupply(_)
                | Self::NeedSupply { .. }
                | Self::Supply(_)
        )
    }
}

/// 调用方提交的一个动作。时间按毫秒，候选、货架和场格从零起算。
///
/// 通过 [`DecisionSession::step`] 提交。货架、阵容、装备和阿哈操作分别使用
/// [`ShopAction`]、[`LineupAction`]、[`GearAction`] 和 [`AhaAction`]，与 [`crate::simulation::Operation`] 共用。
///
/// 还原外部菜单时，用 [`Self::Offer`] 提交已揭晓的整组候选，用 [`Self::Reroll`] 传入实际替换结果。
/// 开战或重入时由调用方给出种子。提交战果和茶歇时借用掉落列表，成功后才取走奖励。
#[derive(Debug)]
pub enum Action<'a> {
    /// 调用方已知的整批候选。打开后保留已展示的顺序和刷新次数。
    Offer(Offer<'a>),
    /// 替换已展示的候选。每次只提交本轮实际发生的变化。
    Reroll(Reroll<'a>),
    /// 确认当前遭遇分支并签发本场战斗。
    ChooseEncounter {
        /// 当前两档遭遇中选择的位置，从零起算。
        index: usize,
        /// 选定分支后签发战斗使用的种子。
        seed: u64,
    },
    /// 为当前场上的目标确认一项光环。
    ChooseSpotlight {
        /// 当前光环候选中的零基位置。
        index: usize,
        /// 接受该光环的上阵角色实例。
        unit: UnitId,
    },
    /// 放弃已经打开的重选，保留旧光环。
    CancelSpotlightReselection,
    /// 暂存当前候选并返回受限备战。
    ReturnToPreparation,
    /// 保留候选和刷新进度，继续未完成的选择。
    ReturnToSelection,
    /// 选择投资、补给、独家代言或好运令牌的选项下标。
    Choose(usize),
    /// 补充当前晶矿的内容。奖励只在开矿后入账。
    Drop(CrystalDrop),
    /// 黄晶矿工稀有判定，普通概率由引擎抽取。
    Mining {
        /// 本次外部判定是否命中稀有结果。
        rare: bool,
    },
    /// 按本局签发的晶矿编号开矿，领取实际到账清单。
    OpenCrystal(CrystalId),
    /// 普通货架、阿哈商品、列车商店和翡翠黑市。购买下标以当前货架为准。
    Shop(ShopAction),
    /// 阵容调整和角色选择。暂停战斗或临时返回备战时只能在允许的区域换位。
    Lineup(LineupAction),
    /// 使用角色装备、消耗品、箱典和聘用书。实例编号在本局内有效。
    Gear(GearAction),
    /// 阿哈专属栏的穿戴、卸下、升级和重铸。普通装备使用 [GearAction]。
    Aha(AhaAction),
    /// 选中奇美拉并消耗匹配的奇美拉投影仪或零食。
    UseGardenItem {
        /// 已取得的奇美拉投影仪或奇巧零食实例。
        item: crate::items::ConsumableId,
        /// 当前在住的目标居民，按种类和星级匹配。
        target: crate::traits::Chimera,
    },
    /// 推进备战时间，处理限时刷新和倒计时。
    Wait(u32),
    /// 设置后续尝试的基础难度，传 None 恢复当前难度档位的默认值。
    EnemyDifficulty(Option<u64>),
    /// 免战牌生效的普通战斗，备战后跳过。
    SkipBattle,
    /// 在正常备战中发起战斗。需要选择遭遇分支时用 [`Self::ChooseEncounter`]。
    Start {
        /// 本次开战及其直接重开使用的种子。
        seed: u64,
    },
    /// 复用当前种子和临时效果签发一次新的尝试。
    Restart,
    /// 暂离当前战斗，旧尝试立即失效。
    Pause,
    /// 用当前场内站位重新进入暂离的战斗。
    Reenter {
        /// 本次重入时用于重新抽取战前效果的种子。
        seed: u64,
    },
    /// 整组重抽当前千星城宝库，成功时消耗本轮刷新机会。
    RefreshTreasury,
    /// 依次领取千星城宝库当前四格奖励。
    ClaimChamber,
    /// 确认菇菇兔变身，显示同一节点的两个候选。确认候选后再提交掉落。
    RevealMimic,
    /// 选择默认茶歇事件并提交原关掉落。成功后取走列表内容。
    TeaBreak(&'a mut Vec<CrystalDrop>),
    /// 选择本轮展示的指定茶歇选项，成功后接收原关掉落。
    TeaOption(crate::companion::TeaOption, &'a mut Vec<CrystalDrop>),
    /// 结算已签发的尝试。传入实际胜负、百分数进度、累计值、所需统计和掉落。
    Finish {
        /// 本次仍有效的战斗签发编号。
        attempt: AttemptId,
        /// 本次实际胜负，运营端另行处理保护或救援。
        result: NodeResult,
        /// 实际完成进度百分数，范围为 `0.0..=100.0`。
        progress: f64,
        /// 包含入战前累计值的跨战计数和本场所需统计。
        report: BattleReport,
        /// 按结算顺序提交的本场晶矿。成功时移走内容，失败时保留供重试。
        drops: &'a mut Vec<CrystalDrop>,
    },
}

/// 动作的即时输出。后续操作通过 [DecisionSession::decision] 查询。
#[derive(Debug)]
pub enum ActionResult {
    /// 操作已完成，可读取下一次决策。
    Applied,
    /// 掉落已登记，返回本局新签发的晶矿编号。
    Crystal(CrystalId),
    /// 开矿后实际收到的奖励，含替换结果和子矿编号。
    Opened(Box<[GrantedCrystalReward]>),
    /// 查看箱子或重铸候选时揭示的四个装备定义编号。
    Equipment([u32; 4]),
    /// 查看聘用书时揭示的四个角色定义编号。
    Hiring([CharacterId; 4]),
    /// 开战、重开或重入后签发的战斗参数。
    Battle(BattleStart),
    /// 节点结算已完成，返回本次收入明细。下一阶段由当前决策给出。
    Settlement(NodeSettlement),
}

/// 失败保留当前局面编号、候选和掉落。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    /// 光环目标、候选或替换条件校验失败。
    Spotlight(SpotlightError),
    /// 当前编号已经改变或动作来自另一决策分支。重新读取决策后再提交。
    StaleDecision,
    /// 当前决策不接受这类动作。
    UnexpectedAction,
    /// 候选、下标或指定对象与当前显示和限制不符。
    InvalidChoice,
    /// 遭遇难度越界、未按升序给出，或不符合本轮的选择和刷新条件。
    InvalidEncounter,
    /// 掉落内容、晶矿品质或目录引用不符合本次请求。
    InvalidDrop,
    /// 该候选或本轮已没有可用刷新机会。
    RefreshUnavailable,
    /// 提交的替换范围或长度不符合当前选择。
    Choice(crate::choice::ChoiceError),
    /// 角色实例已失效或当前不能出售。
    InvalidUnit,
    /// 无法开启该晶矿，或相应位置没有可查看的箱子或聘用书。
    CannotOpen,
    /// 本次穿戴的装备、角色或目标槽位不符合条件。
    CannotEquip,
    /// 装备未在可出售的部品栏中，或当前缺少出售权限。
    CannotSellEquipment,
    /// 投影仪次数、角色资格或放置空间不满足复制条件。
    CannotUseProjector,
    /// 道具与当前奇美拉种类或星级不匹配。
    CannotUseGardenItem,
    /// 开拓商店的开关状态、货位或开拓力不满足操作要求。
    CannotTradeTrailblaze,
    /// 翡翠黑市未开放、商品失效、支付不足或尚无刷新权限。
    CannotTradeJade,
    /// 普通特权卡、商会充能或装备不满足升级要求。
    CannotUsePrivilege,
    /// 阿哈特权卡或目标装备不满足升级要求。
    CannotUseAhaPrivilege,
    /// 缺少可用扳手或目标没有可卸下的装备。
    CannotUseWrench,
    /// 冶金炉、重铸目标或所选候选已不可用。
    CannotUseFurnace,
    /// 好运令牌不足或目标没有可用推荐候选。
    CannotUseLuckyToken,
    /// 两件装备无法按当前配方和库存合成。
    CannotCombine,
    /// 投资选项、刷新品质或发放前提校验失败。
    Investment(InvestmentChoiceError),
    /// 补给组或领取下标校验失败。
    Supply(TakeSupplyError),
    /// 阵容调整违反当前站位规则。
    Position(PositionError),
    /// 商店刷新或货位购买未通过交易检查。
    Purchase(PurchaseError),
    /// 当前无法支付经验价格或已达到商店上限。
    BuyXp(BuyXpError),
    /// 开战、跳过或重入前的节点与备战检查失败。
    Start(StartBattleError),
    /// 尝试编号、进度、战报或结束方式未通过结算检查。
    Finish(FinishNodeError),
    /// 当前路线阶段与请求不匹配。
    Route(WrongRouteStage),
}

/// 由 [`MatchSession::into_decisions`] 创建，保存当前菜单和决策编号。
///
/// 先调用 [`Self::decision`] 读取本轮视图，再把编号与一条 [`Action`] 传给 [`Self::step`]。
/// 成功后重新读取编号和视图。失败时保留已展示的候选，可用原编号提交修正后的动作。
/// 复制会话时新副本拥有独立的决策编号。要按种子自动生成候选，使用 [`crate::simulation::RunSession`]。
#[derive(Debug)]
pub struct DecisionSession {
    session: MatchSession,
    id: DecisionId,
    menu: Option<Menu>,
    preparation_view: bool,
}

impl Clone for DecisionSession {
    fn clone(&self) -> Self {
        Self {
            session: self.session.clone(),
            id: DecisionId::initial(),
            menu: self.menu.clone(),
            preparation_view: self.preparation_view,
        }
    }
}

impl MatchSession {
    /// 结清恢复局面时已触发的商店奖励，开始按当前决策推进。
    ///
    /// ```
    /// use run_core::{Layout, RunState, route::RouteProgress, board::CharacterCatalog};
    /// use run_core::route::session::{Action, ActionError, Decision, MatchSession, ShopAction};
    /// let catalog = CharacterCatalog::new([vec![], vec![], vec![], vec![], vec![]]);
    /// let run = RunState::empty(Layout { offers: 3, field: 4, bench: 2 }, catalog.into());
    /// let session = MatchSession::new(run, RouteProgress::default()).unwrap();
    /// let mut game = session.into_decisions(|_| 0);
    /// let (id, decision) = game.decision();
    /// assert_eq!(decision, Decision::Preparation);
    /// game.step(id, Action::Shop(ShopAction::Lock(true)), |_| 0).unwrap();
    /// assert!(game.session().run().shop().locked());
    /// assert!(matches!(game.step(id, Action::Shop(ShopAction::Lock(false)), |_| 0), Err(ActionError::StaleDecision)));
    /// ```
    pub fn into_decisions(mut self, mut below: impl FnMut(usize) -> usize) -> DecisionSession {
        if let Some(run) = self.between_battles() {
            run.sync_chamber(&mut below);
            run.resolve_shop_rewards(&mut below);
            run.open_character_offers(&mut below);
            run.traits.open_recruitment(below);
        }
        DecisionSession {
            session: self,
            id: DecisionId::initial(),
            menu: None,
            preparation_view: false,
        }
    }
}

impl DecisionSession {
    /// 读取对局。战斗端用本次尝试编号提取阵容，策略侧按当前视野构造观测。
    pub fn session(&self) -> &MatchSession {
        &self.session
    }

    /// 读取当前输入编号和决策。查询保留随机源和已展示的候选。
    pub fn decision(&self) -> (DecisionId, Decision<'_>) {
        (self.id, self.next_decision())
    }

    /// 仅读取本节点已经揭示的名单。开战、暂离后保留实际选中的分支。
    pub fn enemy_preview(&self) -> Option<crate::opponents::EnemyPreview> {
        use crate::opponents::{EncounterPreview, EnemyPreview};
        let game = &self.session;
        if let Some(start) = game.issued.as_deref() {
            return game.lineup(start).map(EnemyPreview::Current);
        }
        let route = game.route();
        if matches!(
            route.stage(),
            crate::route::RouteStage::Finished | crate::route::RouteStage::SupplyChoice
        ) || route.tea_due()
            || game.run().companion.treasury().is_some()
        {
            return None;
        }
        if route.current().kind == crate::route::NodeKind::Encounter {
            let Some(Menu::Encounters(round)) = &self.menu else {
                return None;
            };
            let [left, right] = round.options();
            let branch = |difficulty| {
                Some(EncounterPreview {
                    difficulty,
                    enemy_difficulty: game.enemy_difficulty_for(Some(difficulty)).2,
                    lineup: game.lineup_for(Some(difficulty))?,
                })
            };
            return Some(EnemyPreview::Encounters([branch(left)?, branch(right)?]));
        }
        game.lineup_for(None).map(EnemyPreview::Current)
    }

    fn next_decision(&self) -> Decision<'_> {
        use RouteStage::*;
        let route = self.session.route();
        let run = self.session.run();
        // 角色强制选择可中断换位等子流程。保留原菜单，最后一轮确认后继续。
        if let Some((star, options)) = run.console_offer() {
            return Decision::SilverWolf { star, options };
        }
        if run.traits.has_svarog_offer() {
            return Decision::Svarog(run.traits.svarog_choices());
        }
        if let Some(options) = run.aha_templates() {
            return Decision::AhaTemplates(options);
        }
        let stage = match route.stage() {
            BattleStarted => return Decision::Battle(run.last_attempt),
            BattlePaused => return Decision::Paused,
            Finished | Stale => return Decision::Finished,
            EndorsementChoice { options, .. } => return Decision::Endorsement { options },
            InvestmentChoice | QualityInvestmentChoice | InvestmentGrant => {
                Decision::NeedInvestments {
                    plane: route.plane(),
                    requirements: route.investment_requirements(),
                    fixed_refreshes: route.fixed_investment_refreshes(),
                }
            }
            SupplyChoice => Decision::NeedSupply {
                equipment_per_group: route.required_supply_equipment(),
            },
            NodeEntered => run
                .pending_spotlight_reselection()
                .filter(|_| run.has_spotlight_target())
                .map_or(Decision::Preparation, Decision::NeedSpotlightReselection),
        };
        if let Some(crystal) = run.crystals.next_investment() {
            return Decision::InvestmentCrystal(crystal);
        }
        if run.crystals.pending_loot() != 0 {
            return Decision::Loot {
                remaining: run.crystals.pending_loot(),
            };
        }
        if let Some(source) = run.crystals.pending_mining().next() {
            return Decision::Mining { source };
        }
        if self.menu.is_none()
            && matches!(stage, Decision::Preparation)
            && let Some(vault) = run.traits.chamber_vault()
        {
            return Decision::ChamberTreasury(vault);
        }
        if self.menu.is_none()
            && matches!(stage, Decision::Preparation)
            && let Some(offer) = run.traits.recruitment()
        {
            return Decision::Chimeras(offer);
        }
        if self.preparation_view
            && let Some(menu) = &self.menu
        {
            return menu.preparation();
        }
        self.menu
            .as_ref()
            .map_or(stage, |menu| menu.decision(&self.session))
    }

    /// 仅接受当前编号的一个动作。校验成功后结清本次奖励，再开放下一次输入。
    /// 错误时保留当前决策编号。战果、茶歇只在成功时取走掉落，填错晶矿内容可以补交。
    /// 随机源接收正上界，返回小于上界的下标。
    ///
    /// # 错误
    ///
    /// 凭证不属于本次决策时返回 [`ActionError::StaleDecision`]，操作与菜单不匹配时返回
    /// [`ActionError::UnexpectedAction`]。校验失败保留原编号。抽取回调由调用方持有，
    /// 需要回退外部随机源时，在调用前保留它的副本。
    pub fn step(
        &mut self,
        id: DecisionId,
        action: Action<'_>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<ActionResult, ActionError> {
        if id != self.id {
            return Err(ActionError::StaleDecision);
        }
        let result = self.apply(action, &mut below)?;
        if let Some(run) = self.session.between_battles() {
            // 已经打开的光环轮锁定原槽位，允许待选时换人；确认或取消后再按人数暂停。
            if !matches!(self.menu, Some(Menu::Spotlights(_))) {
                run.sync_moon_game();
            }
            run.sync_templates();
            run.sync_chamber(&mut below);
            run.check_contract(false);
            run.resolve_shop_rewards(&mut below);
            run.open_character_offers(&mut below);
            run.traits.open_recruitment(below);
        }
        self.id.step += 1;
        Ok(result)
    }

    fn apply(
        &mut self,
        action: Action<'_>,
        below: crate::effect::Draw<'_>,
    ) -> Result<ActionResult, ActionError> {
        use Action as A;
        use ActionError as E;
        use ActionResult as R;
        use Decision as D;

        match action {
            A::Offer(offer) => return self.offer(offer).map(|()| R::Applied),
            A::Reroll(reroll) => return self.reroll(reroll, below).map(|()| R::Applied),
            A::Choose(index) => return self.choose(index, below).map(|()| R::Applied),
            _ => {}
        }

        match (self.next_decision(), action) {
            (D::Encounters { options, .. }, A::ChooseEncounter { index, seed }) => {
                let difficulty = *options.get(index).ok_or(E::InvalidChoice)?;
                let battle = self
                    .session
                    .start_branch(Some(difficulty), || seed)
                    .map_err(E::Start)?;
                self.menu = None;
                return Ok(R::Battle(battle));
            }
            (D::Spotlights { .. }, A::ChooseSpotlight { index, unit }) => {
                let Some(Menu::Spotlights(round)) = &self.menu else {
                    unreachable!()
                };
                let plane = self.session.route.plane();
                round
                    .choose(&mut self.session.run, plane, index, unit, below)
                    .map_err(E::Spotlight)?;
                self.menu = None;
            }
            (D::Spotlights { mode, .. }, A::CancelSpotlightReselection) if mode.is_voluntary() => {
                self.menu = None;
            }
            (view, A::ReturnToPreparation) if view.can_return_to_preparation() => {
                self.preparation_view = true
            }
            (D::ChoicePreparation { .. }, A::ReturnToSelection) => self.preparation_view = false,
            (
                D::ChoicePreparation { can_move: true, .. },
                A::Lineup(LineupAction::Swap(
                    a @ (Position::Field(_) | Position::Bench(_)),
                    b @ (Position::Field(_) | Position::Bench(_)),
                )),
            ) => {
                self.session.reposition(a, b).map_err(E::Position)?;
            }
            (D::InvestmentCrystal(_), A::Drop(drop)) => {
                return self
                    .session
                    .resolve_investment_crystal(drop)
                    .map(R::Crystal)
                    .ok_or(E::InvalidDrop);
            }
            (D::Loot { .. }, A::Drop(drop)) => {
                return self
                    .session
                    .resolve_loot(drop)
                    .map(R::Crystal)
                    .ok_or(E::InvalidDrop);
            }
            (D::Mining { .. }, A::Mining { rare }) => {
                // 普通判定未命中也会消费这一次矿工请求。
                self.session.resolve_mining(rare, below);
            }
            (view, A::OpenCrystal(id)) if view.can_open_crystal() => {
                return self
                    .session
                    .open_crystal(id)
                    .map(R::Opened)
                    .ok_or(E::CannotOpen);
            }
            (D::Preparation | D::Paused | D::Battle(_), A::EnemyDifficulty(value)) => {
                self.session.set_base_enemy_difficulty(value);
            }
            (D::Paused, A::Lineup(LineupAction::Swap(a, b))) => {
                self.session.reposition(a, b).map_err(E::Position)?
            }
            (D::ChamberTreasury(_), A::RefreshTreasury) => self
                .session
                .run
                .refresh_chamber(below)
                .then_some(())
                .ok_or(E::InvalidChoice)?,
            (D::ChamberTreasury(_), A::ClaimChamber) => self
                .session
                .run
                .claim_chamber()
                .then_some(())
                .ok_or(E::InvalidChoice)?,
            (D::Preparation, action) => return self.prepare(action, below),
            (D::Battle(_), A::Restart) => {
                return self
                    .session
                    .restart_battle()
                    .map(R::Battle)
                    .map_err(E::Route);
            }
            (D::Battle(_), A::Pause) => self.session.leave_battle().map_err(E::Route)?,
            (D::Paused, A::Reenter { seed }) => {
                return self
                    .session
                    .reenter_battle(|| seed)
                    .map(R::Battle)
                    .map_err(E::Start);
            }
            (
                D::Battle(_),
                A::Finish {
                    attempt,
                    result,
                    progress,
                    report,
                    drops,
                },
            ) => {
                Self::validate_drops(self.session.run(), drops)?;
                let (payout, _) = self
                    .session
                    .finish_battle_with_report(attempt, result, progress, report, drops, below)
                    .map_err(E::Finish)?;
                return Ok(R::Settlement(payout));
            }
            _ => return Err(E::UnexpectedAction),
        }
        Ok(R::Applied)
    }

    fn prepare(
        &mut self,
        action: Action<'_>,
        below: crate::effect::Draw<'_>,
    ) -> Result<ActionResult, ActionError> {
        use Action as A;
        use ActionError as E;
        use ActionResult as R;
        let game = &mut self.session;
        match action {
            A::SkipBattle => {
                game.skip_battle(below).map_err(E::Start)?;
            }
            A::Start { seed } => {
                return game.start_battle(|| seed).map(R::Battle).map_err(E::Start);
            }
            A::RefreshTreasury => {
                if !game.run.can_refresh_treasury() {
                    return Err(E::InvalidChoice);
                }
                game.run.refresh_treasury(below);
            }
            A::RevealMimic => {
                game.route.check_mimic(&game.run).map_err(E::Finish)?;
                game.run.companion.reveal_mimic(below);
            }
            A::TeaOption(option, drops) => {
                Self::validate_drops(game.run(), drops)?;
                let (payout, _) = game
                    .route
                    .take_tea(&mut game.run, option, drops, below)
                    .map_err(E::Finish)?;
                return Ok(R::Settlement(payout));
            }
            A::TeaBreak(drops) => {
                Self::validate_drops(game.run(), drops)?;
                let (payout, _) = game.claim_tea_break(drops, below).map_err(E::Finish)?;
                return Ok(R::Settlement(payout));
            }
            A::Lineup(action) => action.apply(game)?,
            A::Shop(action) => action.apply(&mut game.run, below)?,
            A::Gear(action) => return action.apply(self, below),
            A::Aha(action) => {
                return action.apply(&mut game.run, below);
            }
            A::UseGardenItem { item, target } => game
                .run
                .use_garden_item(item, target)
                .then_some(())
                .ok_or(E::CannotUseGardenItem)?,
            A::Wait(ms) => {
                game.advance_preparation_time(ms, below).map_err(E::Route)?;
            }

            _ => return Err(E::UnexpectedAction),
        }
        Ok(R::Applied)
    }

    fn validate_drops(run: &crate::RunState, drops: &[CrystalDrop]) -> Result<(), ActionError> {
        if drops.iter().all(|d| d.valid_for(run)) {
            Ok(())
        } else {
            Err(ActionError::InvalidDrop)
        }
    }
}
