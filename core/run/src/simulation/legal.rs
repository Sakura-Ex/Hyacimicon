//! 提供面向当前视野的指令。候选只来自可见货架、持有物和当前菜单。
use super::{
    ActionError, Decision, DecisionSession, Error, Operation, RunSession, State, StepId, actions,
};
use crate::route::session::{AhaAction, GearAction, LineupAction, ShopAction};
use crate::{
    Position, RunState,
    board::BenchOccupant,
    items::{Consumable, EquipmentLocation, ReforgeTarget},
    route::{NodeKind, session::AttemptId},
    spotlight::SpotlightMode,
};

/// 需要调用方填写参数的操作。每个决策最多开放一类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterizedAction {
    /// 开局可以提交任意有效的 [crate::shop::DifficultyStage]。
    SetDifficulty,
    /// 备战可推进指定的毫秒数。
    Wait,
    /// 战斗端应按本次尝试编号提交实际战果。
    Finish(AttemptId),
}

/// 一次决策的操作列表。推进前可直接用 [Self::step] 和 [Self::operations] 中的一项提交。
#[derive(Clone, Debug, PartialEq)]
pub struct LegalActions {
    /// 生成列表时的凭证。某项成功后需重新查询。
    pub step: StepId,
    /// 可直接提交的离散操作。互换只列一次，锁店只列切换方向，备战中省略两个空格互换。
    pub operations: Vec<Operation>,
    /// 当前可用的参数化操作。提交时补齐 [Operation] 的相应参数。
    pub parameterized: Option<ParameterizedAction>,
}

impl RunSession {
    /// 检查本步的操作和目标。保留当前决策、金币、奖励、随机流和诊断日志。
    /// 回放时也按游戏规则判断，记录匹配由 [Self::submit] 另行检查。
    ///
    /// ```
    /// use run_core::simulation::{Error, Operation, RunSession};
    /// let mut game = RunSession::new(28);
    /// let id = game.decision().0;
    /// game.validate_action(id, &Operation::Refresh).unwrap();
    /// game.submit(id, Operation::Refresh).unwrap();
    /// assert_eq!(game.validate_action(id, &Operation::Choose(0)), Err(Error::Stale));
    /// ```
    pub fn validate_action(&self, step: StepId, operation: &Operation) -> Result<(), Error> {
        self.check_step(step)?;
        match &self.state {
            State::Opening {
                options,
                refresh_available,
                ..
            } => match operation {
                Operation::SetDifficulty(_) => Ok(()),
                Operation::Refresh if *refresh_available => Ok(()),
                Operation::Choose(i) => options
                    .get(*i)
                    .map(|_| ())
                    .ok_or(Error::Action(ActionError::InvalidChoice)),
                _ => Err(Error::Unexpected),
            },
            State::Playing(game) => actions::validate(game, operation),
        }
    }

    /// 枚举当前决策的可用操作。终局返回空表。隐藏候选须经展示操作才能选择。
    ///
    /// ```
    /// use run_core::simulation::{Operation, ParameterizedAction, RunSession};
    /// let mut game = RunSession::new(7);
    /// let choices = game.legal_actions();
    /// assert_eq!(choices.parameterized, Some(ParameterizedAction::SetDifficulty));
    /// assert!(choices.operations.contains(&Operation::Refresh));
    /// game.submit(choices.step, Operation::Refresh).unwrap();
    /// assert_eq!(game.legal_actions().operations.len(), 3);
    /// ```
    pub fn legal_actions(&self) -> LegalActions {
        let mut operations = Vec::new();
        let parameterized = match &self.state {
            State::Opening {
                options,
                refresh_available,
                ..
            } => {
                choices(&mut operations, options.len());
                if *refresh_available {
                    operations.push(Operation::Refresh)
                }
                Some(ParameterizedAction::SetDifficulty)
            }
            State::Playing(game) => {
                let extra = candidates(game, &mut operations);
                operations.retain(|op| actions::validate(game, op).is_ok());
                extra
            }
        };
        LegalActions {
            step: self.step,
            operations,
            parameterized,
        }
    }
}

fn choices(ops: &mut Vec<Operation>, count: usize) {
    ops.extend((0..count).map(Operation::Choose))
}

fn candidates(game: &DecisionSession, ops: &mut Vec<Operation>) -> Option<ParameterizedAction> {
    use Decision as D;
    use Operation as O;
    let view = game.decision().1;
    let run = game.session().run();
    if view.can_open_crystal() {
        ops.extend(run.crystals.pending().map(|(id, _)| O::OpenCrystal(id)));
    }
    match view {
        D::Finished => {}
        D::NeedSpotlightReselection(_)
        | D::InvestmentCrystal(_)
        | D::Loot { .. }
        | D::Mining { .. }
        | D::NeedInvestments { .. }
        | D::NeedSupply { .. } => ops.push(O::Reveal),
        D::Preparation => {
            preparation(game, ops);
            return Some(ParameterizedAction::Wait);
        }
        D::Battle(id) => {
            ops.extend([O::Restart, O::Pause]);
            return Some(ParameterizedAction::Finish(id));
        }
        D::Paused => {
            swaps(run, Movement::Field, ops);
            ops.push(O::Reenter);
        }
        D::ChoicePreparation { can_move, .. } => {
            if can_move {
                swaps(run, Movement::FieldAndBench, ops)
            }
            ops.push(O::ReturnToSelection);
        }
        D::Encounters {
            options,
            refresh_available,
            ..
        } => {
            choices(ops, options.len());
            if refresh_available {
                ops.push(O::Refresh)
            }
        }
        D::Spotlights { options, .. } => {
            for index in 0..options.len() {
                for unit in run.board.fielded_units() {
                    ops.push(O::ChooseSpotlight { index, unit });
                }
                ops.push(O::RefreshSlot(index))
            }
        }
        D::SilverWolf { options, .. } => choices(ops, options.len()),
        D::Svarog(options) => choices(ops, options.len()),
        D::AhaTemplates(options) => choices(ops, options.len()),
        D::ChamberTreasury(_) => ops.extend([O::RefreshTreasury, O::ClaimTreasury]),
        D::Chimeras(offer) => {
            choices(ops, offer.choices.len());
            if offer.can_refresh {
                ops.push(O::Refresh)
            }
        }
        D::Endorsement { options } => choices(ops, options.len()),
        D::LuckyToken { options, .. } => choices(ops, options.len()),
        D::Investments { options, .. } | D::InvestmentSlots { options, .. } => {
            choices(ops, options.len());
            if let D::InvestmentSlots { refreshes, .. } = view {
                ops.extend(
                    refreshes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| **n > 0)
                        .map(|(i, _)| O::RefreshSlot(i)),
                );
            }
        }
        D::Supply(groups) | D::RefreshableSupply(groups) => {
            choices(ops, groups.len());
            if matches!(view, D::RefreshableSupply(_)) {
                ops.push(O::Refresh)
            }
        }
    }
    if view.can_return_to_preparation() {
        ops.push(O::ReturnToPreparation);
    }
    if matches!(view, D::Spotlights { .. }) {
        ops.push(O::CancelSpotlightReselection);
    }
    None
}

enum Movement {
    Field,
    FieldAndBench,
    All,
}
fn swaps(run: &RunState, area: Movement, ops: &mut Vec<Operation>) {
    let mut slots: Vec<_> = run
        .board
        .field_slots()
        .enumerate()
        .map(|(i, x)| (Position::Field(i), x.is_some()))
        .collect();
    if !matches!(area, Movement::Field) {
        for (position, slot) in run.board.reserve_slots() {
            if matches!(area, Movement::FieldAndBench) && matches!(position, Position::Overflow(_))
            {
                break;
            }
            slots.push((position, slot.is_some()));
        }
    }
    for (i, &(a, left)) in slots.iter().enumerate() {
        for &(b, right) in &slots[i + 1..] {
            if left || right {
                ops.push(Operation::Lineup(LineupAction::Swap(a, b)));
            }
        }
    }
}

fn preparation(game: &DecisionSession, ops: &mut Vec<Operation>) {
    use Operation as O;
    let run = game.session().run();
    if game.session().route().current().kind == NodeKind::Encounter {
        ops.push(O::Reveal)
    } else {
        ops.push(O::Start)
    }
    if game.session().can_skip_battle() {
        ops.push(O::SkipBattle)
    }
    if game.session().route().current().kind == NodeKind::Reward {
        if run.companion.treasury().is_some() {
            ops.extend([O::RefreshTreasury, O::ClaimTreasury]);
        } else if game.session().route().tea_due() {
            ops.push(O::TeaBreak);
            ops.extend(run.tea_options().into_iter().skip(1).map(O::TeaOption));
        }
    }
    ops.extend([
        O::Shop(ShopAction::BuyXp),
        O::Shop(ShopAction::Refresh),
        O::Shop(ShopAction::Lock(!run.shop.locked())),
    ]);
    for (i, offer) in run.shop.offers().iter().enumerate() {
        if offer.is_some() {
            ops.push(O::Shop(ShopAction::Buy(i)))
        }
    }
    if run.aha_offer_price().is_some() {
        ops.push(O::Shop(ShopAction::BuyAha))
    }
    if let Some(market) = run.jade_market() {
        ops.extend(
            market
                .offers()
                .map(|offer| O::Shop(ShopAction::BuyJade(offer.sku))),
        );
        if market.can_refresh() {
            ops.push(O::Shop(ShopAction::RefreshJade));
        }
    }
    if let Some(shop) = run.traits.trailblaze_shop() {
        if shop.is_open() {
            ops.extend(
                shop.offers()
                    .map(|(i, _)| O::Shop(ShopAction::BuyTrailblaze(i))),
            );
            ops.push(O::Shop(ShopAction::CloseTrailblaze));
        } else {
            ops.push(O::Shop(ShopAction::OpenTrailblaze))
        }
    }
    ops.extend(
        [
            SpotlightMode::Boss,
            SpotlightMode::Recast,
            SpotlightMode::Moon,
        ]
        .into_iter()
        .chain(
            run.spotlights
                .owned()
                .map(|r| SpotlightMode::Reselect(r.handle)),
        )
        .map(O::OpenSpotlight),
    );
    ops.extend(
        run.imbibitor_options()
            .iter()
            .copied()
            .map(|id| O::Lineup(LineupAction::ChooseImbibitorTrait(id))),
    );
    ops.extend(
        game.session()
            .phainon_sacrifices()
            .into_iter()
            .map(|(owner, source, _)| {
                O::Lineup(LineupAction::SacrificeToPhainon { owner, source })
            }),
    );
    if run.s2_tier(crate::traits::DANCE) > 0 {
        for (i, &left) in run.board.field().iter().enumerate() {
            if let Some(first) = left {
                ops.extend(
                    run.board.field()[i + 1..].iter().flatten().map(|&second| {
                        O::Lineup(LineupAction::ChooseDancePartners { first, second })
                    }),
                );
            }
        }
    }
    if run.s2_tier(crate::traits::RANGER) > 0 {
        ops.extend(
            run.board
                .front()
                .iter()
                .flatten()
                .map(|&target| O::Lineup(LineupAction::ChooseRanger { target })),
        );
    }
    if run.spotlights.owned().next().is_some() {
        for student in run.board.fielded_units() {
            for mentor in run.board.fielded_units() {
                if student != mentor {
                    ops.push(O::Lineup(LineupAction::ChooseMentor { student, mentor }));
                }
            }
        }
    }
    swaps(run, Movement::All, ops);
    for (pos, slot) in run.board.reserve_slots() {
        if let Some(BenchOccupant::Box(_)) = slot {
            ops.push(O::Gear(GearAction::ViewBox(pos)));
            ops.extend((0..4).map(|choice| O::Gear(GearAction::ChooseBox(pos, choice))));
        }
    }
    inventory(run, ops);
}

fn inventory(run: &RunState, ops: &mut Vec<Operation>) {
    use Operation as O;
    let bag = run
        .items
        .equipment()
        .iter()
        .filter(|piece| piece.location == EquipmentLocation::Bag)
        .map(|piece| piece.instance_id);
    for first in bag.clone() {
        ops.push(O::Gear(GearAction::SellEquipment(first)));
        if run.items.furnace_uses() > 0 {
            ops.push(O::Gear(GearAction::UseFurnace(
                ReforgeTarget::BagEquipment(first),
            )))
        }
        // 合成成功沿用第一件实例号，两种次序都保留。
        for second in bag.clone() {
            if first != second {
                ops.push(O::Gear(GearAction::CombineInBag(first, second)));
            }
        }
    }
    let has_wrench = run.items.removal_wrench_uses() > 0 || run.items.has_precision_wrench();
    let projectors = run.items.projectors();
    for (unit, _) in run.units() {
        ops.push(O::Lineup(LineupAction::Sell(unit)));
        if run.items.lucky_tokens() > 0 {
            ops.push(O::Gear(GearAction::UseLuckyToken(unit)))
        }
        if run.items.furnace_uses() > 0 {
            ops.push(O::Gear(GearAction::UseFurnace(ReforgeTarget::Character(
                unit,
            ))))
        }
        if has_wrench {
            ops.push(O::Gear(GearAction::UseWrench(unit)))
        }
        for (kind, uses) in projectors {
            if uses > 0 {
                ops.push(O::Gear(GearAction::UseProjector { kind, target: unit }))
            }
        }
        ops.extend(
            bag.clone()
                .map(|instance| O::Gear(GearAction::Equip { instance, unit })),
        );
    }
    for item in run.items.aha_bag() {
        let instance = item.instance_id;
        ops.push(O::Aha(AhaAction::Equip(instance)));
        ops.extend(
            run.units()
                .map(|(unit, _)| O::Aha(AhaAction::EquipOnCharacter { instance, unit })),
        );
    }
    for item in run.items.consumables() {
        let id = item.id;
        match item.kind {
            Consumable::PrivilegeCard | Consumable::ChamberCard => {
                ops.extend(run.items.equipment().iter().map(|piece| {
                    O::Gear(GearAction::UsePrivilege {
                        card: id,
                        instance: piece.instance_id,
                    })
                }));
            }
            Consumable::AhaRemovalWrench => ops.push(O::Aha(AhaAction::UseWrench(id))),
            Consumable::AhaPrivilegeCard | Consumable::AhaFurnace => {
                for piece in run.traits.aha_slots().iter().flatten() {
                    let target = piece.instance_id;
                    if item.kind == Consumable::AhaPrivilegeCard {
                        ops.push(O::Aha(AhaAction::UsePrivilege { card: id, target }))
                    } else {
                        ops.push(O::Aha(AhaAction::ViewFurnace {
                            furnace: id,
                            target,
                        }));
                        ops.extend((0..4).map(|choice| {
                            O::Aha(AhaAction::UseFurnace {
                                furnace: id,
                                target,
                                choice,
                            })
                        }));
                    }
                }
            }
            Consumable::ChimeraProjector | Consumable::ChimeraSnack => {
                if let Some(garden) = run.traits.garden() {
                    for &target in garden.residents() {
                        let action = O::UseGardenItem { item: id, target };
                        if !ops.contains(&action) {
                            ops.push(action)
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
