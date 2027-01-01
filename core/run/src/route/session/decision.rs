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
    Chimeras(crate::traits::Recruitment),
    /// 千星宝库。可刷新一次，整组领取后返回原节点。
    ChamberTreasury(crate::traits::ChamberVault),
    /// 银狼 LV.999 的当前星级。按升星顺序逐轮确认。
    SilverWolf {
        star: u8,
        options: [crate::traits::ConsoleId; 2],
    },
    /// 克拉拉首轮三选一，后续通常有四项。标价由改装表提供。
    Svarog(&'a [crate::board::EnhancementId]),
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
#[derive(Debug)]
pub enum Action<'a> {
    /// 调用方已知的整批候选。打开后保留已展示的顺序和刷新次数。
    Offer(Offer<'a>),
    /// 替换已展示的候选。每次只提交本轮实际发生的变化。
    Reroll(Reroll<'a>),
    /// 确认当前遭遇分支并签发本场战斗。
    ChooseEncounter {
        index: usize,
        seed: u64,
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
    /// 选择投资、补给、独家代言或好运令牌的选项下标。
    Choose(usize),
    /// 补充当前晶矿的内容。奖励只在开矿后入账。
    Drop(CrystalDrop),
    /// 黄晶矿工稀有判定，普通概率由引擎抽取。
    Mining {
        rare: bool,
    },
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
        item: crate::items::ConsumableId,
        target: crate::traits::Chimera,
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
