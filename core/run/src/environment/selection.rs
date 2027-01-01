//! 开局候选、版本校验和确认后的一次性发放。
use super::*;
/// 开局环境菜单的一格。构造 [`EnvironmentAction`] 时取当前显示项的编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentOption {
    /// 本次待选中的候选编号。首屏为 `0..=2`，整组刷新后为 `3..=5`。
    pub option_id: u8,
    /// 当前候选关联的赛季和环境。
    pub environment: EnvironmentId,
    /// 当前是否还允许整组刷新一次。
    pub refresh_available: bool,
}

/// selection_id 由调用方为每次开局唯一分配。revision 只在本次待选中计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentAction {
    /// 创建 [`EnvironmentSelection`] 时分配的本次开局编号。
    pub selection_id: u64,
    /// 生成该动作时读到的 [`EnvironmentSelection::revision`]。
    pub revision: u8,
    /// 当前候选的 [`EnvironmentOption::option_id`]。整组刷新后需要重新读取。
    pub option_id: u8,
}

/// 一次开局的三选一菜单。先读 [`Self::options`] 和 [`Self::revision`]，按当前候选构造动作，最后用 [`Self::choose`] 确认。确认成功后菜单关闭。
#[derive(Debug)]
pub struct EnvironmentSelection {
    id: u64,
    revision: u8,
    menu: Option<ChoiceState<[EnvironmentOption; 3]>>,
}

impl EnvironmentSelection {
    /// 按传入顺序打开三选一，默认关闭整组刷新。`id` 由调用方为每次开局分配，`season` 为赛季编号。
    /// 不属于该赛季的环境会返回 [`crate::environment::SelectionError::OutsideSeason`]。
    pub fn new(id: u64, season: u32, portals: [u32; 3]) -> Result<Self, EnvironmentError> {
        Self::with_full_refresh(id, season, portals, false)
    }
    /// 解锁全盘刷新后可整组刷新一次。
    pub fn with_full_refresh(
        id: u64,
        season: u32,
        portals: [u32; 3],
        unlocked: bool,
    ) -> Result<Self, EnvironmentError> {
        let environments = portals.map(|portal_id| EnvironmentId { season, portal_id });
        for environment in environments {
            environment.check_season()?;
        }
        let options = std::array::from_fn(|slot| EnvironmentOption {
            option_id: slot as u8,
            environment: environments[slot],
            refresh_available: unlocked,
        });
        let menu = ChoiceState::new(options, RefreshRule::group(u32::from(unlocked)))
            .map_err(|err| EnvironmentError::Selection(SelectionError::Menu(err)))?;
        Ok(Self {
            id,
            revision: 0,
            menu: Some(menu),
        })
    }

    /// 按展示顺序返回当前三个候选。确认成功后返回 `None`。
    pub fn options(&self) -> Option<&[EnvironmentOption; 3]> {
        self.menu.as_ref().map(ChoiceState::options)
    }

    /// 返回本次待选的版本号。初始为零，刷新或确认成功后加一，失败时保持原值。
    pub fn revision(&self) -> u8 {
        self.revision
    }

    fn option(
        &mut self,
        action: EnvironmentAction,
    ) -> Result<(&mut ChoiceState<[EnvironmentOption; 3]>, usize), EnvironmentError> {
        let menu = self.menu.as_mut().ok_or(EnvironmentError::Selection(
            SelectionError::AlreadyConfirmed,
        ))?;
        if action.selection_id != self.id {
            return Err(EnvironmentError::Selection(SelectionError::WrongSelection));
        }
        if action.revision != self.revision {
            return Err(EnvironmentError::Selection(SelectionError::StaleRevision));
        }
        let slot = menu
            .options()
            .iter()
            .position(|opt| opt.option_id == action.option_id)
            .ok_or(EnvironmentError::Selection(SelectionError::UnknownOption))?;
        Ok((menu, slot))
    }

    /// 用当前任一选项校验动作身份。三项校验全部通过后一起换号。
    ///
    /// 替换项须属于同一赛季，彼此不同且与原三项互异。检查失败时保留版本和刷新机会。
    ///
    /// # 示例
    ///
    /// ```
    /// use run_core::environment::{
    ///     EnvironmentAction, EnvironmentError, EnvironmentSelection, SelectionError,
    /// };
    ///
    /// let mut menu = EnvironmentSelection::with_full_refresh(7, 2, [101, 102, 103], true)?;
    /// let first = EnvironmentAction {
    ///     selection_id: 7, revision: menu.revision(), option_id: menu.options().unwrap()[0].option_id,
    /// };
    /// menu.refresh(first, [104, 105, 108])?;
    /// assert_eq!(menu.revision(), 1);
    /// assert_eq!(
    ///     menu.refresh(first, [111, 112, 113]),
    ///     Err(EnvironmentError::Selection(SelectionError::StaleRevision)),
    /// );
    /// assert_eq!(menu.options().unwrap()[0].environment.portal_id, 104);
    /// # Ok::<(), EnvironmentError>(())
    /// ```
    pub fn refresh(
        &mut self,
        action: EnvironmentAction,
        replacement: [u32; 3],
    ) -> Result<(), EnvironmentError> {
        let (menu, _) = self.option(action)?;
        let target = RefreshTarget::All;
        menu.preview(target).map_err(|err| match err {
            ChoiceError::Spent => EnvironmentError::Selection(SelectionError::RefreshSpent),
            other => EnvironmentError::Selection(SelectionError::Menu(other)),
        })?;
        let mut next = *menu.options();
        for (option, portal) in next.iter_mut().zip(replacement) {
            option.environment.portal_id = portal;
            option.environment.check_season()?;
            option.option_id += 3;
            option.refresh_available = false;
        }
        for (index, option) in next.iter().enumerate() {
            if menu
                .options()
                .iter()
                .chain(&next[..index])
                .any(|other| other.environment == option.environment)
            {
                return Err(EnvironmentError::Selection(
                    SelectionError::DuplicateEnvironment(option.environment),
                ));
            }
        }
        menu.refresh(target, next, None)
            .map_err(|err| EnvironmentError::Selection(SelectionError::Menu(err)))?;
        self.revision += 1;
        Ok(())
    }

    /// 确认当前候选，完成开局放置、环境效果和首次发牌。返回可直接交给 [`crate::MatchSession::new`] 的 1-1 局面与路线。
    ///
    /// `opening` 中的角色和 `inputs` 中的回放值须来自同一份目录。每次抽取给出正上界 `n`，
    /// `below(n)` 须返回 `0..n` 内的下标。成功后菜单关闭，调用 [`Self::options`] 将得到 `None`。
    ///
    /// # 错误
    ///
    /// 动作过期、缺少回放值或开局阵容无效时，返回相应的 [`EnvironmentError`]。
    /// 失败保留当前候选和版本，补齐输入后用当前动作重试。
    ///
    /// # 示例
    ///
    /// ```
    /// use run_core::{Layout, MatchSession, Position};
    /// use run_core::board::{CharacterCatalog, CharacterSpec};
    /// use run_core::environment::{EnvironmentAction, EnvironmentInputs, EnvironmentSelection};
    /// use run_core::route::{StandardOpening, session::{Action, Decision, ShopAction}};
    ///
    /// let card = CharacterSpec { max_stars: 3 };
    /// let catalog = CharacterCatalog::new([vec![card; 2], vec![card; 2], vec![], vec![], vec![]]);
    /// let lineup = [
    ///     (catalog.character_id(1, 0), Position::Field(0)),
    ///     (catalog.character_id(1, 1), Position::Field(1)),
    ///     (catalog.character_id(2, 0), Position::Field(2)),
    ///     (catalog.character_id(2, 1), Position::Bench(0)),
    /// ];
    /// let opening = StandardOpening {
    ///     layout: Layout { offers: 5, field: 4, bench: 8 },
    ///     catalog: catalog.into(),
    ///     starting_hp: 100,
    ///     lineup,
    ///     bonuses: Default::default(),
    /// };
    /// let mut menu = EnvironmentSelection::new(9, 2, [104, 105, 108]).unwrap();
    /// let choice = EnvironmentAction { selection_id: 9, revision: menu.revision(), option_id: 0 };
    /// let (run, route) = menu.choose(choice, &opening, &EnvironmentInputs::default(), |_| 0).unwrap();
    /// assert!(menu.options().is_none());
    ///
    /// let mut session = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    /// let (id, view) = session.decision();
    /// assert_eq!(view, Decision::Preparation);
    /// session.step(id, Action::Shop(ShopAction::Lock(true)), |_| 0).unwrap();
    /// assert!(session.session().run().shop().locked());
    /// assert_ne!(id, session.decision().0);
    /// ```
    pub fn choose<const N: usize>(
        &mut self,
        action: EnvironmentAction,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(RunState, RouteProgress), EnvironmentError> {
        self.choose_inner(action, opening, inputs, None, below)
    }
    pub(crate) fn choose_inner<const N: usize>(
        &mut self,
        action: EnvironmentAction,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        stage: Option<crate::shop::DifficultyStage>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(RunState, RouteProgress), EnvironmentError> {
        let (menu, slot) = self.option(action)?;
        let id = menu.options()[slot].environment;
        let mut active = ActiveEnvironment::resolve(id, opening, inputs, stage.is_some())?;
        let expected = if matches!(active.effect, Effect::TalentReserve) {
            3
        } else {
            4
        };
        if N != expected {
            return Err(EnvironmentError::Opening(OpeningError::WrongLineupSize {
                expected,
                actual: N,
            }));
        }
        let mut run = opening
            .prepare()
            .map_err(EnvironmentError::Opening)?
            .with_equipment_catalog(Arc::clone(&inputs.equipment));
        if let Some(stage) = stage {
            assert!(run.set_difficulty_stage(stage));
            let rank = stage.difficulty();
            // DivisionStage 20601：初始生命值独立于后续词缀扣血和累计损失。
            if rank.at_least(crate::Difficulty::A5) {
                run.health.current = run.health.maximum.min(80);
            }
            run.grant_consumable(if rank.at_least(crate::Difficulty::A6) {
                crate::items::Consumable::RemovalWrench
            } else {
                crate::items::Consumable::PrecisionWrench
            });
        }
        if matches!(active.effect, Effect::TalentReserve) {
            for (character, _) in opening.lineup {
                if opening.catalog.get(character).base_cost != 3 {
                    return Err(EnvironmentError::Opening(
                        OpeningError::InvalidReserveMember(character),
                    ));
                }
            }
        } else if let Effect::Concept(pack, balance) = active.effect {
            pack.check_lineup(opening)?;
            let members = active
                .id
                .concept_members()
                .ok_or(EnvironmentError::Unsupported(active.id))?;
            run.pool
                .as_mut()
                .expect("标准开局已建立牌库")
                .double_shop_weights(members);
            match balance {
                ConceptBalance::FromPack => run.set_coins(pack.pack_coins),
                ConceptBalance::Standard => {}
                ConceptBalance::AddToStandard => {
                    run.economy.credit(pack.pack_coins);
                }
            }
        } else {
            let mut costs =
                std::array::from_fn(|i| opening.catalog.get(opening.lineup[i].0).base_cost);
            costs.sort_unstable();
            if !matches!(costs, [1, 1, 2, 2] | [1, 1, 1, 3]) {
                return Err(EnvironmentError::Opening(OpeningError::InvalidCosts(costs)));
            }
        }
        let recruit = match &mut active.effect {
            Effect::Hero { unit, .. } => {
                let character = inputs
                    .hero
                    .ok_or(EnvironmentError::Missing(RequiredInput::Hero))?;
                if !opening.catalog.tier_range(4).contains(&character.index())
                    || opening.catalog.get(character).max_stars < 2
                {
                    return Err(EnvironmentError::Replay(ReplayError::Hero(character)));
                }
                Some((unit, character))
            }
            Effect::Growth { unit, replay, .. } => Some((unit, replay.recruit)),
            _ => None,
        };
        if let Some((unit, character)) = recruit {
            let pos = run.board.reward_position();
            let holder = run.insert_unit(crate::Unit {
                character,
                stars: 2,
            });
            run.write_position(pos, Some(holder));
            *unit = Some(holder);
        }
        // 先按目标环境设置余额，蓝海的额外金币只在确认时结算一次。
        if active.selected != active.id {
            run.economy.credit(6);
        }
        run.last_attempt = crate::route::session::AttemptId::initial(Some((action, id, active.id)));
        if let Effect::Peppy(companion) = &mut active.effect {
            companion.place(&mut run);
        }
        active.install(&mut run);
        run.environment = Some(active);
        run.apply_opening_affixes();
        let route = RouteProgress::opening(&mut run, opening.bonuses, below);
        self.menu = None;
        self.revision += 1;
        Ok((run, route))
    }
}
