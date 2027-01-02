//! 校验战果与结算阶段，再按顺序处理生命、收益、掉落和路线推进。
use super::*;

pub(super) struct CheckedOutcome {
    outcome: NodeOutcome,
    event: CompletedNode,
    opening_coins: u32,
    health_loss: Option<u32>,
    protected: bool,
    rescue: Option<(crate::effect::EffectHandle, crate::UnitId)>,
}

impl RouteProgress {
    pub(super) fn require_settlement_stage(&self) -> Result<(), WrongRouteStage> {
        self.require_stage(if self.current().is_combat() {
            RouteStage::BattleStarted
        } else {
            RouteStage::NodeEntered
        })
    }

    /// 校验结束方式后，一次性发放收益并推进当前路线。
    pub fn finish_node(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(run, outcome, &mut Vec::new(), below)
    }

    /// 在纯运营模拟中附上真实或模拟的战斗明细，计数沿用当前局面。
    pub fn finish_node_with_stats(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        stats: session::BattleStats,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_settlement_stage()
            .map_err(FinishNodeError::WrongStage)?;
        if !matches!(
            outcome,
            NodeOutcome::Combat { .. } | NodeOutcome::RewardBattle { .. }
        ) {
            return Err(FinishNodeError::InvalidOutcome);
        }
        let report = session::BattleReport {
            counters: run.battle_counters,
            stats: Some(stats),
        };
        self.settle_valid_stage(run, outcome, Some(report), None, &mut Vec::new(), below)
    }

    pub(super) fn finish_with_drops(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_settlement_stage()
            .map_err(FinishNodeError::WrongStage)?;
        self.settle_valid_stage(run, outcome, None, None, drops, below)
    }

    // 提交和查询复用同一份战果检查。到此保留替罪羊、物品和所有战斗计数。
    pub(super) fn required_stats(
        &self,
        run: &RunState,
    ) -> currency_wars_rules::investment::ReportNeeds {
        let mut needs = run.required_battle_stats();
        needs.meatball_hits = run.items.needs_meatball_hits();
        needs.assassin_attacks =
            self.current().kind == NodeKind::Battle && run.has_affix(crate::affix::SQUAD_ASSASSIN);
        if self.index + 1 == ROUTE.len() && run.account.great_victory {
            needs.remaining_av = true;
        }
        needs
    }

    pub(super) fn check_outcome(
        &self,
        run: &RunState,
        outcome: NodeOutcome,
        report: Option<session::BattleReport>,
    ) -> Result<CheckedOutcome, FinishNodeError> {
        self.require_current(run)
            .map_err(FinishNodeError::WrongStage)?;
        let node = self.current();
        if self.stage == RouteStage::NodeEntered && node.kind == NodeKind::Reward {
            self.check_preparation(run)
                .map_err(FinishNodeError::PendingPreparation)?;
        }
        if (self.tea_due() || run.companion.treasury().is_some())
            && outcome != NodeOutcome::TeaBreakClaimed
        {
            return Err(FinishNodeError::InvalidOutcome);
        }
        if matches!(
            outcome,
            NodeOutcome::RewardClaimed { .. } | NodeOutcome::RewardBattle { .. }
        ) && run.has_overflow_occupants()
        {
            return Err(FinishNodeError::OverflowOccupied);
        }
        // 替罪羊保留原进度供战报校验。先试算胜利，所有可失败的检查通过后才出售。
        let mut outcome = outcome;
        let mut protected = false;
        let rescue = match &mut outcome {
            NodeOutcome::Combat {
                result,
                progress_percent,
            }
            | NodeOutcome::RewardBattle {
                result,
                progress_percent,
                ..
            } if *result == NodeResult::Loss
                && (0.0..=100.0).contains(progress_percent)
                && run.companion.protects() =>
            {
                *result = NodeResult::Win;
                *progress_percent = 100.;
                protected = true;
                None
            }
            NodeOutcome::Combat { result, .. } | NodeOutcome::RewardBattle { result, .. }
                if *result == NodeResult::Loss =>
            {
                run.scapegoat().inspect(|_| *result = NodeResult::Win)
            }
            _ => None,
        };
        let (event, opening_coins, health_loss) = match (node.kind, outcome) {
            (
                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss,
                NodeOutcome::Combat {
                    result,
                    progress_percent,
                },
            ) => {
                if !(0.0..=100.0).contains(&progress_percent) {
                    return Err(FinishNodeError::InvalidProgress);
                }
                (
                    if node.kind == NodeKind::Boss {
                        CompletedNode::Boss(result)
                    } else {
                        CompletedNode::Battle(result)
                    },
                    self.battle_opening_coins,
                    Some(node.hp_loss(progress_percent, run.shop.difficulty())),
                )
            }
            (
                NodeKind::Reward,
                NodeOutcome::RewardBattle {
                    progress_percent, ..
                },
            ) if !(0.0..=100.0).contains(&progress_percent) => {
                return Err(FinishNodeError::InvalidProgress);
            }
            (
                NodeKind::Reward,
                NodeOutcome::RewardClaimed { opening_coins }
                | NodeOutcome::RewardBattle { opening_coins, .. },
            ) => (CompletedNode::Reward(node), opening_coins, Some(0)),
            (NodeKind::Reward, NodeOutcome::TeaBreakClaimed)
                if (self.tea_due()
                    || run.companion.treasury().is_some()
                    || self.opponents.is_none() && !self.tea_break_claimed)
                    && matches!(node.key, NodeId(1, 8) | NodeId(2, 6) | NodeId(3, 6)) =>
            {
                (CompletedNode::TeaBreak, run.economy.coins(), None)
            }
            _ => return Err(FinishNodeError::InvalidOutcome),
        };
        if outcome != NodeOutcome::TeaBreakClaimed {
            let required = self.required_stats(run);
            let stats = report.and_then(|r| r.stats);
            if stats.is_some_and(|s| {
                s.meatball_hits > 20
                    || !required.meatball_hits && s.meatball_hits != 0
                    || !required.assassin_attacks && s.assassin_attacks != 0
            }) {
                return Err(FinishNodeError::InvalidOutcome);
            }
            if stats.is_none() && !required.is_empty() {
                return Err(FinishNodeError::MissingBattleStats(required));
            }
        }
        Ok(CheckedOutcome {
            outcome,
            event,
            opening_coins,
            health_loss,
            protected,
            rescue,
        })
    }

    pub(super) fn settle_valid_stage(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        report: Option<session::BattleReport>,
        kill_loot: Option<&crate::event::KillLoot>,
        drops: &mut Vec<crate::items::CrystalDrop>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        let CheckedOutcome {
            event,
            opening_coins,
            health_loss,
            outcome,
            protected,
            rescue,
        } = self.check_outcome(run, outcome, report)?;
        let node = self.current();
        let lost_battle = matches!(
            outcome,
            NodeOutcome::Combat {
                result: NodeResult::Loss,
                ..
            } | NodeOutcome::RewardBattle {
                result: NodeResult::Loss,
                ..
            }
        );
        if protected {
            run.companion.protected = true;
        }
        let health_loss = if protected || rescue.is_some() {
            Some(0)
        } else if lost_battle {
            health_loss.map(|amount| {
                amount.saturating_add(u32::from(run.effects.modifiers().keep_streak.unwrap_or(0)))
            })
        } else {
            health_loss
        };
        let perfect_battle = rescue.is_none()
            && match outcome {
                NodeOutcome::Combat {
                    result,
                    progress_percent,
                }
                | NodeOutcome::RewardBattle {
                    result,
                    progress_percent,
                    ..
                } => result == NodeResult::Win && progress_percent == 100.0,
                NodeOutcome::RewardClaimed { .. } | NodeOutcome::TeaBreakClaimed => false,
            };
        let steps = 1 + u8::from(perfect_battle);
        let perfect = perfect_battle || matches!(outcome, NodeOutcome::RewardClaimed { .. });
        let counters = report.map(|r| r.counters);
        let stats = report.and_then(|r| r.stats);
        let mut settlement = run.preview_with_perfect(event, opening_coins, perfect);
        let rewards = stats
            .map(|stats| run.effects.stats_rewards(stats))
            .unwrap_or_default();
        settlement.gold.investment_gold =
            settlement.gold.investment_gold.saturating_add(rewards.gold);
        let played = matches!(
            outcome,
            NodeOutcome::Combat { .. } | NodeOutcome::RewardBattle { .. }
        );
        if played && let Some(stats) = stats {
            if run.has_skill_ticket() {
                settlement.gold.ticket_gold = stats.ticket_gold;
            }
            settlement.trailblaze_power = settlement
                .trailblaze_power
                .saturating_add(run.traits.train_fuel().saturating_mul(stats.train_strikes));
        }
        settlement.shop_xp = settlement.shop_xp.saturating_add(rewards.xp);
        let revival = rewards
            .healing
            .saturating_add(run.effects.battle_healing(event))
            .saturating_add(
                if self.index + 1 == ROUTE.len() && node.kind == NodeKind::Boss {
                    // S2 试算：剩余至少 100 行动值视为一整轮。
                    let great_victory = run.account.great_victory
                        && event == CompletedNode::Boss(NodeResult::Win)
                        && stats.is_some_and(|s| s.remaining_av >= 100);
                    run.effects
                        .final_healing()
                        .saturating_add(40 * u32::from(great_victory))
                } else {
                    0
                },
            );
        let attacks = stats.map_or(0, |s| s.assassin_attacks);
        let health = health_loss
            .map(|loss| crate::effect::CombatHealth::preview(run, loss, revival, attacks));
        if let Some(change) = health {
            change.add_rewards(&mut settlement);
        }
        let remaining = health.map(|change| change.remaining);
        let loss = remaining.map_or(0, |hp| run.health.current.saturating_sub(hp));
        if matches!(
            outcome,
            NodeOutcome::Combat {
                result: NodeResult::Win,
                ..
            } | NodeOutcome::RewardBattle {
                result: NodeResult::Win,
                ..
            }
        ) {
            settlement.gold.investment_gold = settlement
                .gold
                .investment_gold
                .saturating_add(run.victory_bonus(loss));
        }
        settlement.gold.investment_gold = settlement
            .gold
            .investment_gold
            .saturating_add(run.effects.loss_gold(loss));
        let finished =
            remaining == Some(0) && (matches!(outcome, NodeOutcome::Combat { .. }) || loss > 0);
        let gift = run
            .environment
            .as_mut()
            .and_then(|env| env.advance_countdown(steps));
        if let Some(counters) = counters {
            run.battle_counters = counters;
        }
        if let Some(change) = health {
            settlement.gold.claims_gold = change.commit(run);
        }
        run.apply_loss_rewards(loss, &mut below);
        if played {
            let outcome = if perfect_battle {
                BattleOutcome::Perfect
            } else if lost_battle {
                BattleOutcome::Loss
            } else {
                BattleOutcome::Win
            };
            run.dispatch(RunEvent::BattleSettled {
                route: self,
                outcome,
                stats,
                kill_loot,
                draw: &mut below,
            });
        }
        run.apply_settlement(event, settlement, perfect);
        run.check_contract(false);
        let multiplier = run.battle_drop_multiplier(node.kind);
        if let Some((handle, unit)) = rescue {
            run.sacrifice_scapegoat(handle, unit);
        }
        run.grant_battle_drops(drops, multiplier);
        if run.account.basic_armament
            && node.plane() < 3
            && event == CompletedNode::Boss(NodeResult::Win)
        {
            run.grant_basic_items(1, &mut below);
        }
        if outcome != NodeOutcome::TeaBreakClaimed {
            run.settle_wish(perfect);
        }
        if let Some(gift) = gift {
            run.grant_bundle(gift);
        }
        self.enemy_base = None;
        if outcome == NodeOutcome::TeaBreakClaimed {
            self.tea_break_claimed = true;
        }
        if !finished {
            run.resolve_shop_rewards(&mut below);
        }
        let next = if finished {
            self.record_step(run);
            self.stage = RouteStage::Finished;
            RouteChange::Finished
        } else {
            self.advance(run, below)
        };
        Ok((settlement, next))
    }

    /// 结算普通战斗、遭遇或首领战，并将调用方传入的晶矿加入待开列表。
    pub fn finish_combat_node(
        &mut self,
        run: &mut RunState,
        result: NodeResult,
        progress_percent: f64,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::Combat {
                result,
                progress_percent,
            },
            drops,
            below,
        )
    }

    /// 领取一次茶歇奖励。拒绝时保留调用方的掉落列表。
    pub fn claim_tea_break(
        &mut self,
        run: &mut RunState,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if self.tea_due() {
            return self.take_tea(run, run.tea_options()[0], drops, below);
        }
        self.settle_valid_stage(run, NodeOutcome::TeaBreakClaimed, None, None, drops, below)
    }

    pub(super) fn check_mimic(&self, run: &RunState) -> Result<(), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if !run.companion.waiting_for_mimic() || !self.tea_due() {
            return Err(FinishNodeError::InvalidOutcome);
        }
        self.check_outcome(run, NodeOutcome::TeaBreakClaimed, None)
            .map(|_| ())
    }

    pub(super) fn check_tea(
        &self,
        run: &RunState,
        option: crate::companion::TeaOption,
    ) -> Result<(), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if !self.tea_due()
            || !run.tea_options().contains(&option)
            || (run.companion.waiting_for_mimic() && option == crate::companion::TeaOption::Event)
        {
            return Err(FinishNodeError::InvalidOutcome);
        }
        self.check_outcome(run, NodeOutcome::TeaBreakClaimed, None)
            .map(|_| ())
    }

    pub(super) fn take_tea(
        &mut self,
        run: &mut RunState,
        option: crate::companion::TeaOption,
        drops: &mut Vec<crate::items::CrystalDrop>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.check_tea(run, option)?;
        if matches!(run.companion.effect(), 111006 | 111007)
            && option == crate::companion::TeaOption::Event
        {
            use InvestmentQuality::*;
            self.scheduled_choices.push(ScheduledChoice {
                due: self.entered_nodes + 1,
                quality: [Silver, Gold, Prismatic][below(3)],
                refreshes: [crate::choice::RefreshBudget::new(1); 3],
            });
        }
        if option == crate::companion::TeaOption::Event
            && let Some(swap) = advance::Advance::for_event(run.companion.effect())
        {
            self.early_visit = Some(swap);
        }
        run.tea_event(option, &mut below);
        run.resolve_shop_rewards(&mut below);
        self.settle_valid_stage(run, NodeOutcome::TeaBreakClaimed, None, None, drops, below)
    }

    /// 按胜利和实际进度结算奖励关。传入开战余额和 `0.0..=100.0` 的进度百分数。成功时按顺序接收掉落并推进路线，检查失败时保留掉落供修正后重试。
    pub fn finish_reward_battle(
        &mut self,
        run: &mut RunState,
        opening_coins: u32,
        progress_percent: f64,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::RewardBattle {
                result: NodeResult::Win,
                opening_coins,
                progress_percent,
            },
            drops,
            below,
        )
    }

    /// 结算已打满的常规奖励关。成功后按顺序移走本关掉落，保留输入列表的容量。
    pub fn finish_reward_node(
        &mut self,
        run: &mut RunState,
        opening_coins: u32,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::RewardClaimed { opening_coins },
            drops,
            below,
        )
    }
}
