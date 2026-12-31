//! 已通过条件检查的运营事件，同步按固定顺序结清。监听器产生的奖励沿用触发操作的随机源。
//! 预览不发事件。重开复用战前抽取，暂离重进重新签发，最终战果只结算一次。
use crate::{
    CharacterId, Consumable, Equipment, EquipmentLocation, Position, RefreshPayment, RunState,
    UnitId,
    effect::Draw,
    route::{NodeId, NodeKind, RouteNode},
    session::{BattlePromotion, BattleStats},
};
use std::sync::Arc;

/// 本场临时资源。退回备战可重抽，直接重开沿用同一份。
#[derive(Clone, Debug, Default)]
pub(crate) struct BattleRolls {
    pub gear: Vec<Equipment>,
    pub stars: Arc<[BattlePromotion]>,
    pub row_power: Vec<(UnitId, u8)>,
    pub kill_loot: Option<Arc<KillLoot>>,
}

/// 「爆晶矿」按击败顺序签发，矿内物品留在运营端。召唤物不在出场名单内。
#[derive(Debug)]
pub(crate) struct KillLoot {
    pub enemies: u16,
    pub crystals: Vec<(u16, crate::CrystalDrop)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BattleOutcome {
    Perfect,
    Win,
    Loss,
}

pub(crate) enum RunEvent<'a> {
    NodeEntered {
        node: RouteNode,
        number: usize,
        coin_blessing: bool,
        draw: Draw<'a>,
    },
    NodeCompleted {
        kind: NodeKind,
        draw: Draw<'a>,
    },
    NodeSkipped {
        draw: Draw<'a>,
    },
    SupplyTaken,
    ManualRefresh {
        payment: RefreshPayment,
        projectors: u32,
    },
    OffersDealt {
        draw: Draw<'a>,
    },
    CardAcquired {
        character: CharacterId,
        count: u32,
    },
    Promoted {
        unit: UnitId,
        position: Position,
    },
    MergesFinished(UnitId),
    CharacterSold(UnitId),
    FormationChanged {
        outgoing: Option<UnitId>,
        incoming: Option<UnitId>,
    },
    EmblemMoved {
        from: EquipmentLocation,
        to: EquipmentLocation,
    },
    EquipmentChanged(UnitId),
    EquipmentCrafted(usize),
    BattleStarted {
        rolls: &'a mut BattleRolls,
        draw: Draw<'a>,
    },
    BattleSettled {
        route: &'a crate::route::RouteProgress,
        outcome: BattleOutcome,
        stats: Option<BattleStats>,
        kill_loot: Option<&'a KillLoot>,
        draw: Draw<'a>,
    },
}

impl RunState {
    pub(crate) fn dispatch(&mut self, event: RunEvent<'_>) {
        use RunEvent::*;
        match event {
            NodeEntered {
                node,
                number,
                coin_blessing,
                draw,
            } => self.on_node_entered(node, number, coin_blessing, draw),
            NodeCompleted { kind, draw } => {
                self.companion.leave_node();
                self.finish_investment_node(kind, draw);
            }
            NodeSkipped { draw } => {
                self.expire_node_effects(draw);
                self.resolve_shop_rewards(&mut *draw);
            }
            SupplyTaken => self.finish_supply(),
            // 付款提交后、发牌前推进计数，社交达人可在这次发牌补位。
            ManualRefresh {
                payment,
                projectors,
            } => {
                self.count_manual_refresh();
                self.charge_chamber_card(payment);
                self.effects.commit_manual_refresh(payment);
                self.spotlight_shop_refresh();
                for _ in 0..projectors {
                    self.grant_consumable(Consumable::EmployeeProjector);
                }
            }
            OffersDealt { draw } => {
                self.offers_dealt(&mut *draw);
                self.roll_hole(draw);
            }
            CardAcquired { character, count } => {
                self.record_console_acquisition(character, count);
                self.record_spotlight_acquisition(character, count);
            }
            Promoted { unit, position } => {
                self.contract_promoted(unit);
                self.reward_merge(unit);
                self.spotlight_promoted(unit);
                self.ownership_changed(self.unit(unit).character);
                if matches!(position, Position::Field(_)) {
                    self.field_unit_promoted(unit);
                }
            }
            MergesFinished(unit) => self.reward_promotion_pair(unit),
            CharacterSold(id) => {
                if self.effects.disassemble_on_sale() {
                    self.items.recycle_sale(id);
                } else {
                    self.items.return_to_bag(id);
                }
            }
            FormationChanged { outgoing, incoming } => {
                if let Some(id) = outgoing {
                    self.return_implant(id);
                }
                if let Some(id) = incoming {
                    self.sync_suit(id);
                }
                self.field_traits_changed(outgoing, incoming);
            }
            EmblemMoved { from, to } => self.move_emblem(from, to),
            EquipmentChanged(unit) => self.sync_equipped_emblems(unit),
            EquipmentCrafted(n) => self.equipment_crafted(n),
            BattleStarted { rolls, draw } => {
                self.prepare_battle_gear(draw, &mut rolls.gear);
                self.prepare_nano_gear(draw, &mut rolls.gear);
                rolls.stars = self.temporary_stars(draw);
                self.roll_row_power(&mut rolls.row_power, draw);
            }
            BattleSettled {
                route,
                outcome,
                stats,
                kill_loot,
                mut draw,
            } => {
                let perfect = outcome == BattleOutcome::Perfect;
                self.settle_singularity(outcome);
                self.contract_battle(outcome);
                self.record_battle_goals(draw);
                self.finish_member_battle(perfect, outcome == BattleOutcome::Loss, &mut draw);
                self.recruit_after_battle(draw);
                self.settle_console(route.future_nodes(), &mut draw);
                if let Some(stats) = stats {
                    self.effects.commit_stats(stats);
                    self.settle_meatball(stats.meatball_hits);
                    if let Some(plan) = kill_loot {
                        // 与敌方预定的掉落分开发放，遭遇奖励倍率只影响原奖励。
                        for (_, drop) in plan.crystals.iter().take_while(|(n, _)| *n <= stats.kills)
                        {
                            self.add_crystal(drop.quality, drop.contents.clone());
                        }
                    } else {
                        self.roll_kill_drops(stats.kills, draw);
                    }
                }
                if perfect {
                    self.reward_perfect_battle(draw);
                }
            }
        }
    }

    pub(crate) fn enter_plane(&mut self, plane: u8, coin_blessing: bool, draw: Draw<'_>) {
        let plane = usize::from(plane - 1);
        if coin_blessing {
            self.add_crystal(
                crate::CrystalQuality::White,
                [crate::CrystalReward::Coins(2)],
            );
        }
        if plane == 1 && self.account.alloy_master {
            self.grant_consumable(crate::Consumable::Furnace);
            self.grant_consumable(crate::Consumable::RemovalWrench);
        }
        self.grant_plane_items(plane, draw);
        self.effects.grant_plane_credits(plane);
        self.grant_plane_reward();
    }

    fn on_node_entered(
        &mut self,
        node: RouteNode,
        number: usize,
        coin_blessing: bool,
        mut draw: Draw<'_>,
    ) {
        // 开局已经初始化史瓦罗和白厄。额外补给不推进正式节点。
        if number > 1 {
            self.enter_svarog_node();
            self.enter_phainon_node();
        }
        if let NodeId(plane, 1) = node.key {
            self.enter_plane(plane, coin_blessing, draw);
        }
        // 替罪羊等结算可使唱名降档，先暂停额外槽，再派发本节点的光环奖励。
        if self.moon_spotlight().is_some() {
            self.sync_moon_game();
        }
        self.enter_member_node();
        self.spread_blue_stars(&mut draw);
        self.effects.reset_preparation();
        self.advance_diamonds();
        self.enter_contracts(node.kind == NodeKind::Reward);
        self.enter_investment_node(draw);
        self.enter_moon_node();
        self.enter_chamber();
        self.enter_trailblaze_node();
        self.enter_jade_node();
        self.enter_hotel(node.kind == NodeKind::Reward, draw);
        self.enter_garden_node();
        self.grant_entry_recruits();
        self.grant_node_items(node.kind, draw);
        if node.kind == NodeKind::Boss {
            self.enter_environment_boss(usize::from(node.plane() - 1));
        }
        self.apply_environment_entry(number, &mut draw);
        self.grant_level_entry_xp();
        self.resolve_shop_rewards(draw);
    }
}
