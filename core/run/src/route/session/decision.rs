//! 每次只接受当前局面的一次输入。候选由调用方给出，局内只保留已展示的这一组。
use super::{
    AttemptId, BattleReport, BattleStart, CrystalDrop, CrystalId, FinishNodeError,
    GrantedCrystalReward, InvestmentChoiceError, MatchSession, NodeResult, NodeSettlement,
    Position, PositionError, RouteStage, StartBattleError, SupplyOption, TakeSupplyError,
    WrongRouteStage,
};
use crate::{
    BuyXpError, CharacterId, CrystalQuality, InvestmentCrystal, InvestmentId, PurchaseError,
    TraitId, UnitId, environment::InvestmentRequirements,
};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::spotlight::{SpotlightError, SpotlightMode, SpotlightOption};
mod draw;
mod encounter;
mod menus;
pub use draw::InvestmentDrawError;
pub use encounter::EncounterPool;
use menus::Menu;
mod preparation;
mod preview;
mod spotlight;

#[cfg(test)]
mod tests;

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
    NeedSpotlightReselection(crate::EffectHandle),
    /// 遭遇的两个可选难度，从左至右升序。整组最多刷新一次。
    Encounters {
        options: [u8; 2],
        pool: EncounterPool,
        refresh_available: bool,
    },
    /// 光环选择。used 为本轮两格合计刷新次数（含免费），price 为下一次刷新的金币价格。
    Spotlights {
        mode: SpotlightMode,
        options: [SpotlightOption; 2],
        used: u32,
        price: u32,
    },
    /// 已保存待选的备战视图。只开放标出的操作和返回原选择。
    ChoicePreparation {
        can_move: bool,
        can_open_crystal: bool,
    },
    /// 选择招聘对象，达到五人档后每次招聘可以刷新一次。
    Chimeras(crate::Recruitment),
    /// 千星宝库。可刷新一次，整组领取后返回原节点。
    ChamberTreasury(crate::ChamberVault),
    /// 银狼 LV.999 的当前星级。按升星顺序逐轮确认。
    SilverWolf {
        star: u8,
        options: [crate::ConsoleId; 2],
    },
    /// 克拉拉首轮三选一，后续通常有四项。标价由改装表提供。
    Svarog(&'a [crate::EnhancementId]),
    /// 阿哈大悦的四种简易装备。
    AhaTemplates([u32; 4]),
    Preparation,
    /// 常规选择的可用刷新次数由调用方提供。fixed_refreshes 是追加投资解锁后的逐格上限。
    NeedInvestments {
        plane: u8,
        requirements: Option<InvestmentRequirements>,
        fixed_refreshes: Option<[u8; 3]>,
    },
    /// 独家代言的三件进阶装备，使用 [Action::Choose] 确认。
    Endorsement {
        options: [u32; 3],
    },
    /// 已为目标抽出的四件推荐装备，选择后消耗一枚好运令牌。
    LuckyToken {
        unit: UnitId,
        options: [u32; 4],
    },
    Investments {
        options: [InvestmentId; 3],
        refreshes: u8,
    },
    /// 已知每格的独立刷新次数，数组按显示顺序返回。
    InvestmentSlots {
        options: [InvestmentId; 3],
        refreshes: [u8; 3],
    },
    NeedSupply {
        equipment_per_group: Option<usize>,
    },
    Supply(&'a [SupplyGroup]),
    /// 已确认可整组刷新一次，成功后回到普通补给选择。
    RefreshableSupply(&'a [SupplyGroup]),
    InvestmentCrystal(InvestmentCrystal),
    Loot {
        remaining: u32,
    },
    Mining {
        source: CrystalQuality,
    },
    Battle(AttemptId),
    Paused,
    Finished,
}

impl Decision<'_> {
    fn can_swap(self, a: Position, b: Position) -> bool {
        matches!(
            (self, a, b),
            (Self::Preparation | Self::Paused, _, _)
                | (
                    Self::ChoicePreparation { can_move: true, .. },
                    Position::Field(_) | Position::Bench(_),
                    Position::Field(_) | Position::Bench(_),
                )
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
#[derive(Debug)]
pub enum Action<'a> {
    /// 备战完成后，在当前遭遇节点提交两档难度和已确认的账号权限。
    OfferEncounters {
        options: [u8; 2],
        pool: EncounterPool,
        refreshable: bool,
    },
    /// 一次替换两个难度。提交顺序为低难度在左。
    RefreshEncounters([u8; 2]),
    /// 确认当前遭遇分支并签发本场战斗。
    ChooseEncounter {
        index: usize,
        seed: u64,
    },
    /// 打开已知的光环二选一。重选机会在成功打开时消耗。
    OfferSpotlights {
        mode: SpotlightMode,
        options: [SpotlightOption; 2],
    },
    /// 只替换一格光环，成功后付费。
    RefreshSpotlight {
        index: usize,
        replacement: SpotlightOption,
    },
    /// 为当前场上的目标确认一项光环。
    ChooseSpotlight {
        index: usize,
        unit: UnitId,
    },
    /// 放弃已经打开的重选，保留旧光环。
    CancelSpotlightReselection,
    /// 暂存当前候选并返回受限备战。
    ReturnToPreparation,
    /// 保留候选和刷新进度，继续未完成的选择。
    ReturnToSelection,
    /// 整组刷新回放。追加选择和银·金·彩使用逐格入口。
    OfferInvestments {
        options: [InvestmentId; 3],
        refreshes: u8,
    },
    /// 整组回放一次提交三格。
    RefreshInvestments([InvestmentId; 3]),
    /// 逐格展示投资。基础次数为零时禁止刷新，解锁后常规投资加上环境次数，每格最多 255 次。
    /// 追加投资用路线指定次数。
    OfferInvestmentSlots {
        options: [InvestmentId; 3],
        base_refreshes_per_slot: u8,
    },
    /// 按零基下标替换一格，保留原品质和其他候选。
    RefreshInvestmentSlot {
        index: usize,
        replacement: InvestmentId,
    },
    /// 补给按显示顺序提交。角色和装备须在本局目录中，成功后会话保存这批候选。
    OfferSupply(&'a [SupplyOption<'a>]),
    /// 已确认有全盘刷新时提供本轮补给。
    OfferRefreshableSupply(&'a [SupplyOption<'a>]),
    /// 提交与当前补给组数相同的整批替换结果。
    RefreshSupply(&'a [SupplyOption<'a>]),
    /// 选择投资、补给、独家代言或好运令牌的选项下标。
    Choose(usize),
    /// 补充当前晶矿的内容。奖励只在开矿后入账。
    Drop(CrystalDrop),
    /// 黄晶矿工稀有判定，普通概率由引擎抽取。
    Mining {
        rare: bool,
    },
    OpenCrystal(CrystalId),
    Buy(usize),
    /// 选中奇美拉并消耗匹配的奇美拉投影仪或零食。
    UseGardenItem {
        item: crate::ConsumableId,
        target: crate::Chimera,
    },
    /// 本节点首次开店时揭示货位。
    OpenTrailblaze,
    BuyTrailblaze(usize),
    BuyJade(crate::JadeSku),
    RefreshJade,
    CloseTrailblaze,
    BuyAha,
    /// 将专属栏的一件装备穿给阿哈。
    EquipAha(crate::AhaEquipmentId),
    /// 将专属栏的一件装备穿给普通角色，需持有独乐乐不如众乐乐。
    EquipAhaOnCharacter {
        instance: crate::AhaEquipmentId,
        unit: UnitId,
    },
    UseAhaWrench(crate::ConsumableId),
    UseAhaPrivilege {
        card: crate::ConsumableId,
        target: crate::AhaEquipmentId,
    },
    ViewAhaFurnace {
        furnace: crate::ConsumableId,
        target: crate::AhaEquipmentId,
    },
    UseAhaFurnace {
        furnace: crate::ConsumableId,
        target: crate::AhaEquipmentId,
        choice: usize,
    },
    RefreshChimeras,
    BuyXp,
    RefreshShop,
    LockShop(bool),
    Sell(UnitId),
    /// 出售指定实例的部品栏装备。
    SellEquipment(u32),
    /// 在正常备战阶段对指定角色使用一枚投影仪。
    UseProjector {
        kind: crate::ProjectorKind,
        target: UnitId,
    },
    /// 优先用精密扳手卸下指定角色的装备。
    UseWrench(UnitId),
    /// 用普通冶金炉重铸部品栏装备或指定角色穿戴的装备。
    UseFurnace(crate::ReforgeTarget),
    /// 从该角色的推荐装备中抽取四件，使用 Choose 选一件放入部品栏。
    UseLuckyToken(UnitId),
    /// 使用部品栏中两件装备的实例编号合成。
    CombineInBag(u32, u32),
    Swap(Position, Position),
    Equip {
        instance: u32,
        unit: UnitId,
    },
    /// 揭晓箱典或聘用书的四个选项。重复查看沿用首次结果。
    ViewBox(Position),
    ChooseBox(Position, usize),
    /// 消耗指定普通特权卡升级装备，产物回到部品栏。
    UsePrivilege {
        card: crate::ConsumableId,
        instance: u32,
    },
    /// 将一张符合条件的卡转化为场上白厄的永久薪火。
    SacrificeToPhainon {
        owner: UnitId,
        source: UnitId,
    },
    /// 为梦境交织指定两位场上舞伴。
    ChooseDancePartners {
        first: UnitId,
        second: UnitId,
    },
    /// 任命一名前台角色为巡海游侠。
    ChooseRanger {
        target: UnitId,
    },
    ChooseImbibitorTrait(TraitId),
    /// 为持有从师的场上角色指定另一名场上角色为师父。
    ChooseMentor {
        student: UnitId,
        mentor: UnitId,
    },
    /// 推进备战时间，处理限时刷新和倒计时。
    Wait(u32),
    /// 设置后续尝试的基础难度，传 None 恢复当前难度档位的默认值。
    EnemyDifficulty(Option<u64>),
    /// 免战牌生效的普通战斗，备战后跳过。
    SkipBattle,
    Start {
        seed: u64,
    },
    Restart,
    Pause,
    Reenter {
        seed: u64,
    },
    RefreshTreasury,
    ClaimChamber,
    /// 确认菇菇兔变身，显示同一节点的两个候选。确认候选后再提交掉落。
    RevealMimic,
    TeaBreak(&'a mut Vec<CrystalDrop>),
    TeaOption(crate::companion::TeaOption, &'a mut Vec<CrystalDrop>),
    /// 结算已签发的尝试。传入实际胜负、百分数进度、累计值、所需统计和掉落。
    Finish {
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        drops: &'a mut Vec<CrystalDrop>,
    },
}

/// 动作的即时输出。后续操作通过 [DecisionSession::decision] 查询。
#[derive(Debug)]
pub enum ActionResult {
    Applied,
    Crystal(CrystalId),
    Opened(Box<[GrantedCrystalReward]>),
    Equipment([u32; 4]),
    Hiring([CharacterId; 4]),
    Battle(BattleStart),
    Settlement(NodeSettlement),
}

/// 失败保留当前局面编号、候选和掉落。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    Spotlight(SpotlightError),
    StaleDecision,
    UnexpectedAction,
    InvalidChoice,
    /// 遭遇难度越界、未按升序给出，或不符合本轮的选择和刷新条件。
    InvalidEncounter,
    InvalidDrop,
    RefreshUnavailable,
    /// 提交的替换范围或长度不符合当前选择。
    Choice(crate::choice::ChoiceError),
    InvalidUnit,
    CannotOpen,
    CannotEquip,
    CannotSellEquipment,
    CannotUseProjector,
    CannotUseGardenItem,
    CannotTradeTrailblaze,
    CannotTradeJade,
    CannotUsePrivilege,
    CannotUseAhaPrivilege,
    CannotUseWrench,
    CannotUseFurnace,
    CannotUseLuckyToken,
    CannotCombine,
    Investment(InvestmentChoiceError),
    Supply(TakeSupplyError),
    Position(PositionError),
    Purchase(PurchaseError),
    BuyXp(BuyXpError),
    Start(StartBattleError),
    Finish(FinishNodeError),
    Route(WrongRouteStage),
}

/// 在现有对局上保存当前可见候选和输入编号。路线、货架、奖励及角色仍由原模块维护。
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

// 升级招募和额外副本可能当场合成。将新阵容触发的奖励放在下一次决策前结清。
fn settle_offers(
    run: &mut crate::RunState,
    freeze_spotlights: bool,
    mut below: impl FnMut(usize) -> usize,
) {
    while run.has_pending_shop_rewards() {
        run.resolve_shop_rewards(&mut below);
        // 合成可能把星徽移给场上角色。经验线只突破一次，突破触发的升级奖励也在本步结清。
        if !freeze_spotlights {
            run.sync_moon_game();
        }
        run.sync_templates();
        run.sync_chamber(&mut below);
        run.check_contract(false);
    }
    run.open_character_offers(&mut below);
    run.open_recruitment(below);
}

impl MatchSession {
    /// 结清恢复局面时已触发的商店奖励，开始按当前决策推进。
    ///
    /// ```
    /// use run_core::{CharacterCatalog, Layout, RunState, route::RouteProgress};
    /// use run_core::session::{Action, ActionError, Decision, MatchSession};
    /// let catalog = CharacterCatalog::new([vec![], vec![], vec![], vec![], vec![]]);
    /// let run = RunState::empty(Layout { offers: 3, field: 4, bench: 2 }, catalog.into());
    /// let session = MatchSession::new(run, RouteProgress::default()).unwrap();
    /// let mut game = session.into_decisions(|_| 0);
    /// let (id, decision) = game.decision();
    /// assert_eq!(decision, Decision::Preparation);
    /// game.step(id, Action::LockShop(true), |_| 0).unwrap();
    /// assert!(game.session().run().shop_locked());
    /// assert!(matches!(game.step(id, Action::LockShop(false), |_| 0), Err(ActionError::StaleDecision)));
    /// ```
    pub fn into_decisions(mut self, mut below: impl FnMut(usize) -> usize) -> DecisionSession {
        if let Some(run) = self.between_battles() {
            run.sync_chamber(&mut below);
            settle_offers(run, false, below);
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
            || game.run().treasury().is_some()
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
        if run.has_svarog_offer() {
            return Decision::Svarog(run.svarog_choices());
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
        if let Some(crystal) = run.next_investment_crystal() {
            return Decision::InvestmentCrystal(crystal);
        }
        if run.pending_loot() != 0 {
            return Decision::Loot {
                remaining: run.pending_loot(),
            };
        }
        if let Some(source) = run.pending_mining().next() {
            return Decision::Mining { source };
        }
        if self.menu.is_none()
            && matches!(stage, Decision::Preparation)
            && let Some(vault) = run.chamber_vault()
        {
            return Decision::ChamberTreasury(vault);
        }
        if self.menu.is_none()
            && matches!(stage, Decision::Preparation)
            && let Some(offer) = run.recruitment()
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
            let freeze_spotlights = matches!(self.menu, Some(Menu::Spotlights(_)));
            if !freeze_spotlights {
                run.sync_moon_game();
            }
            run.sync_templates();
            run.sync_chamber(&mut below);
            run.check_contract(false);
            settle_offers(run, freeze_spotlights, below);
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

        match (self.next_decision(), action) {
            (D::SilverWolf { .. }, A::Choose(i)) => {
                if !self.session.run.pick_console(i) {
                    return Err(E::InvalidChoice);
                }
            }
            (D::Svarog(_), A::Choose(i)) => {
                if !self.session.run.pick_svarog(i) {
                    return Err(E::InvalidChoice);
                }
            }
            (D::AhaTemplates(_), A::Choose(i)) => {
                if !self.session.run.pick_aha_template(i) {
                    return Err(E::InvalidChoice);
                }
            }
            (
                D::Preparation,
                A::OfferEncounters {
                    options,
                    pool,
                    refreshable,
                },
            ) => {
                self.menu = Some(Menu::Encounters(encounter::Round::open(
                    &self.session,
                    options,
                    pool,
                    refreshable,
                )?));
            }
            (D::Encounters { .. }, A::RefreshEncounters(options)) => {
                let Some(Menu::Encounters(round)) = &mut self.menu else {
                    unreachable!()
                };
                round.refresh(options)?;
            }
            (D::Encounters { options, .. }, A::ChooseEncounter { index, seed }) => {
                let difficulty = *options.get(index).ok_or(E::InvalidChoice)?;
                let battle = self
                    .session
                    .start_branch(Some(difficulty), || seed)
                    .map_err(E::Start)?;
                self.menu = None;
                return Ok(R::Battle(battle));
            }
            (
                D::Preparation | D::NeedSpotlightReselection(_),
                A::OfferSpotlights { mode, options },
            ) => {
                let round = crate::spotlight::Round::open(&mut self.session, mode, options)
                    .map_err(E::Spotlight)?;
                self.menu = Some(Menu::Spotlights(round));
            }
            (D::Spotlights { .. }, A::RefreshSpotlight { index, replacement }) => {
                let Some(Menu::Spotlights(round)) = &mut self.menu else {
                    unreachable!()
                };
                round
                    .refresh(&mut self.session.run, index, replacement)
                    .map_err(E::Spotlight)?;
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
            (
                D::Investments { .. }
                | D::InvestmentSlots { .. }
                | D::Supply(_)
                | D::RefreshableSupply(_)
                | D::Spotlights { .. },
                A::ReturnToPreparation,
            ) => {
                self.preparation_view = true;
            }
            (D::ChoicePreparation { .. }, A::ReturnToSelection) => self.preparation_view = false,
            (view, A::Swap(a, b)) if view.can_swap(a, b) => {
                self.session.reposition(a, b).map_err(E::Position)?;
            }
            (D::NeedInvestments { .. }, A::OfferInvestments { options, refreshes }) => {
                self.menu = Some(Menu::investments(
                    &mut self.session,
                    options,
                    refreshes,
                    false,
                )?);
            }
            (
                D::NeedInvestments { .. },
                A::OfferInvestmentSlots {
                    options,
                    base_refreshes_per_slot,
                },
            ) => {
                self.menu = Some(Menu::investments(
                    &mut self.session,
                    options,
                    base_refreshes_per_slot,
                    true,
                )?);
            }
            (D::Investments { refreshes: 0, .. }, A::RefreshInvestments(_)) => {
                return Err(E::RefreshUnavailable);
            }
            (D::Investments { .. }, A::RefreshInvestments(options)) => {
                self.menu
                    .as_mut()
                    .ok_or(E::UnexpectedAction)?
                    .refresh_group(&mut self.session, options)?;
            }
            (D::InvestmentSlots { .. }, A::RefreshInvestmentSlot { index, replacement }) => {
                self.menu
                    .as_mut()
                    .ok_or(E::UnexpectedAction)?
                    .refresh_slot(&mut self.session, index, replacement)?;
            }
            (D::NeedSupply { .. }, A::OfferSupply(options)) => {
                self.menu = Some(Menu::supply(&self.session, options, false)?);
            }
            (D::NeedSupply { .. }, A::OfferRefreshableSupply(options)) => {
                self.menu = Some(Menu::supply(&self.session, options, true)?);
            }
            (D::RefreshableSupply(_), A::RefreshSupply(options)) => {
                self.menu
                    .as_mut()
                    .ok_or(E::UnexpectedAction)?
                    .refresh_supply(&self.session, options)?;
            }
            (D::Supply(_), A::RefreshSupply(_)) => return Err(E::RefreshUnavailable),
            (
                D::InvestmentSlots { options, .. } | D::Investments { options, .. },
                A::Choose(index),
            ) => {
                let id = *options.get(index).ok_or(E::InvalidChoice)?;
                self.session
                    .route
                    .grant_investment(&mut self.session.run, id, below)
                    .map_err(E::Investment)?;
                self.menu = None;
            }
            (D::Chimeras(offer), A::Choose(index)) => {
                let choice = *offer.choices.get(index).ok_or(E::InvalidChoice)?;
                if !self.session.run.choose_recruitment(choice) {
                    return Err(E::InvalidChoice);
                }
            }
            (D::Chimeras(_), A::RefreshChimeras) => {
                self.session
                    .run
                    .refresh_recruitment(below)
                    .ok_or(E::RefreshUnavailable)?;
            }
            (D::Preparation, A::UseLuckyToken(unit)) => {
                let options = self
                    .session
                    .run
                    .lucky_token_options(unit, below)
                    .ok_or(E::CannotUseLuckyToken)?;
                self.menu = Some(Menu::LuckyToken { unit, options });
            }
            (D::LuckyToken { options, .. }, A::Choose(index)) => {
                let item = *options.get(index).ok_or(E::InvalidChoice)?;
                self.session.run.claim_lucky_token(item);
                self.menu = None;
            }
            (D::Endorsement { options }, A::Choose(index)) => {
                if index >= options.len() {
                    return Err(E::InvalidChoice);
                }
                self.session
                    .take_endorsement(index, below)
                    .map_err(E::Investment)?;
            }
            (D::Supply(_) | D::RefreshableSupply(_), A::Choose(index)) => {
                let Some(Menu::Supply(groups)) = &self.menu else {
                    unreachable!()
                };
                let groups = groups.options();
                if index >= groups.len() {
                    return Err(E::InvalidChoice);
                }
                self.session.route.grant_supply(
                    &mut self.session.run,
                    index,
                    groups.len(),
                    |i| groups[i].option(),
                    below,
                );
                self.menu = None;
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
            (D::Preparation, A::SkipBattle) => {
                self.session.skip_battle(below).map_err(E::Start)?;
            }
            (D::Preparation, A::Start { seed }) => {
                return self
                    .session
                    .start_battle(|| seed)
                    .map(R::Battle)
                    .map_err(E::Start);
            }
            (D::ChamberTreasury(_), A::RefreshTreasury) => {
                if !self.session.run.refresh_chamber(below) {
                    return Err(E::InvalidChoice);
                }
            }
            (D::ChamberTreasury(_), A::ClaimChamber) => {
                if !self.session.run.claim_chamber() {
                    return Err(E::InvalidChoice);
                }
            }
            (D::Preparation, A::RefreshTreasury) => {
                if !self.session.run.can_refresh_treasury() {
                    return Err(E::InvalidChoice);
                }
                self.session.run.refresh_treasury(below);
                return Ok(R::Applied);
            }
            (D::Preparation, A::RevealMimic) => {
                self.session
                    .route
                    .check_mimic(&self.session.run)
                    .map_err(E::Finish)?;
                self.session.run.companion.reveal_mimic(below);
            }
            (D::Preparation, A::TeaOption(option, drops)) => {
                self.validate_drops(drops)?;
                let (payout, _) = self
                    .session
                    .route
                    .take_tea(&mut self.session.run, option, drops, below)
                    .map_err(E::Finish)?;
                return Ok(R::Settlement(payout));
            }
            (D::Preparation, A::TeaBreak(drops)) => {
                self.validate_drops(drops)?;
                let (payout, _) = self
                    .session
                    .claim_tea_break(drops, below)
                    .map_err(E::Finish)?;
                return Ok(R::Settlement(payout));
            }
            (D::Preparation, action) => return self.session.prepare(action, below),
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
                self.validate_drops(drops)?;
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

    fn validate_drops(&self, drops: &[CrystalDrop]) -> Result<(), ActionError> {
        if drops.iter().all(|d| d.valid_for(self.session.run())) {
            Ok(())
        } else {
            Err(ActionError::InvalidDrop)
        }
    }
}
