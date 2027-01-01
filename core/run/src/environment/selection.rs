//! 开局候选、版本校验和确认后的一次性发放。
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentOption {
    pub option_id: u8,
    pub environment: EnvironmentId,
    pub refresh_available: bool,
}

/// selection_id 由调用方为每次开局唯一分配。revision 只在本次待选中计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentAction {
    pub selection_id: u64,
    pub revision: u8,
    pub option_id: u8,
}

#[derive(Debug)]
pub struct EnvironmentSelection {
    id: u64,
    revision: u8,
    menu: Option<ChoiceState<[EnvironmentOption; 3]>>,
}

impl EnvironmentSelection {
    /// 保持输入顺序，不根据名称、书册标志或已实现范围重抽。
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

    pub fn options(&self) -> Option<&[EnvironmentOption; 3]> {
        self.menu.as_ref().map(ChoiceState::options)
    }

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

    /// 成功后关闭选择，返回可交给 MatchSession::new 的 1-1 局面。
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
