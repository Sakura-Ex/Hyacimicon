//! 对局持有运营状态。每次尝试只将只读局面与战斗种子交给战斗端。
//! 用 [MatchSession::into_decisions] 开始决策，读取 [DecisionSession::decision] 后用 [DecisionSession::step] 提交一个动作。
mod counters;
mod decision;
mod input;
pub use counters::{CharacterGrowth, CounterFields};
pub use decision::{
    Action, ActionError, ActionResult, Decision, DecisionId, DecisionSession, EncounterPool,
    InvestmentDrawError, SupplyGroup,
};
pub use input::{
    BattleInput, BattleInputError, BattleUnitInput, SilverWolfEffects, TraitRecipient,
};

use crate::event::{BattleRolls, RunEvent};
use crate::route::{
    FinishNodeError, RouteChange, RouteProgress, RouteStage, StartBattleError, WrongRouteStage,
};
use crate::{
    CrystalDrop, CrystalId, GrantedCrystalReward, NodeResult, NodeSettlement, Position,
    PositionError, RunState, SupplyOption, TakeSupplyError,
    environment::{EnvironmentAction, EnvironmentId, InvestmentChoiceError, InvestmentQuality},
};
use currency_wars_rules::{ImbibitorLunaePath, LineupTrait};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AttemptId {
    // 确认动作、所选环境和实际生效环境共同标识开局。
    opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    number: u64,
}

impl std::fmt::Debug for AttemptId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 隐藏进程内签发顺序，让相同局面的调试输出保持一致。
        f.debug_struct("AttemptId")
            .field("opening", &self.opening)
            .finish_non_exhaustive()
    }
}

impl AttemptId {
    pub(crate) fn initial(
        opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    ) -> Self {
        Self { opening, number: 0 }
    }
}

pub use crate::traits::{
    BattleChimera, BattleGarden, ChimeraEffect, ChimeraTrigger, CounterKing, EnergyRules,
    UltimateTargets,
};
pub use currency_wars_rules::investment::{
    BattleStats, DamageReduction, Dissolution, EntryRules, HitRules, ImplantTrigger,
    InvestmentBonuses, MemberBonuses, PowerRules, ReportNeeds, TrailblazeImplant, TrainRules,
    TraitRules, WaveTarget,
};

/// 一名成员在本次战斗中的临时提拔。重开战斗沿用同一份结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattlePromotion {
    pub unit: crate::UnitId,
    /// 合并各次提拔和原卡星级后的最终星数。
    pub stars: u8,
    /// 本次提拔额外提供的前后台强度百分数。
    pub power: u16,
}

impl BattlePromotion {
    /// 星级按原卡分别求值并取最高值，额外强度相加。每个场上实例只保留一项。
    pub(crate) fn merge(self, list: &mut Vec<Self>) {
        if let Some(current) = list.iter_mut().find(|p| p.unit == self.unit) {
            current.stars = current.stars.max(self.stars);
            current.power = current.power.saturating_add(self.power);
        } else {
            list.push(self);
        }
    }
}

impl RunState {
    pub(crate) fn combat_stars(&self, temporary: &[BattlePromotion], id: crate::UnitId) -> u8 {
        temporary
            .iter()
            .find(|p| p.unit == id)
            .map_or_else(|| self.unit(id).stars, |p| p.stars)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleStart {
    /// 按本次签发时的场上阵容计算。
    pub investment: InvestmentBonuses,
    /// 本场需要战斗端统计的项目。提交战果时缺少所需统计可以补交。
    pub required_stats: ReportNeeds,
    /// 本场投资和光环合并后的临时提拔。战斗名单和队伍效果已使用该星级。
    pub temporary_stars: Arc<[BattlePromotion]>,
    /// GridFightLevelBaseValue 的关卡基础攻击，按实际路线节点签发。
    pub level_base_attack: u32,
    pub id: AttemptId,
    pub seed: u64,
    /// 遭遇二选一确定的分支难度（1 至 4），由战斗端选用对应敌人。其他战斗和未提供分支的回放为 None。
    pub encounter_difficulty: Option<u8>,
    /// 选择分支后的奖励档位。免费升舱可将遭遇 4 提至第 5 档，敌人仍按原难度出现。
    pub encounter_reward_level: Option<u8>,
    /// 本次尝试的节点状态。重开、暂离再进保留原标记。
    pub fury: super::NodeFury,
    /// 当前小难度对应的敌人基础难度。临时修正单独传递。
    pub base_enemy_difficulty: u64,
    /// 本次尝试使用的敌人难度增减值，包含选定的遭遇分支。
    pub enemy_difficulty_delta: i16,
    /// 已应用当局修正的敌人难度，最低为配置表的 0 级。
    pub enemy_difficulty: u64,
    /// 按本次位面和最终难度计算的倍率。生命倍率溢出时为 None。
    pub enemy_stats: Option<crate::EnemyDifficultyStats>,
    pub front_damage: super::FrontDamage,
    /// 前台 1 号格（场格下标 0）的生命增幅百分数，空格不转移。
    pub first_slot_hp_bonus: u8,
    pub opening_enemy_loss: u16,
    pub opening_front_shield: u16,
}

use crate::generated_run_catalog::LEVEL_BASE_ATTACK;

impl RunState {
    /// 备战时可读的装备效果来源。复制不生成库存实例，卸装后立即消失。
    pub fn battle_equipment(&self, recipient: crate::UnitId) -> Vec<crate::Equipment> {
        self.battle_equipment_with(recipient, &[])
    }

    pub(crate) fn battle_equipment_with(
        &self,
        recipient: crate::UnitId,
        temporary: &[crate::Equipment],
    ) -> Vec<crate::Equipment> {
        self.battle_loadout(recipient, temporary).0
    }
    fn battle_loadout(
        &self,
        recipient: crate::UnitId,
        temporary: &[crate::Equipment],
    ) -> (Vec<crate::Equipment>, Option<crate::Equipment>) {
        let mut implant = None;
        let copied = self
            .twin_dragons()
            .and_then(|(moon, companion)| (moon == recipient).then_some(companion));
        let mut items: Vec<_> = self
            .equipment()
            .iter()
            .filter(|piece| !temporary.iter().any(|t| t.instance_id == piece.instance_id))
            .chain(temporary)
            .filter_map(|&item| {
                if item.location == (crate::EquipmentLocation::Implant { unit: recipient }) {
                    implant = Some(item);
                    return None;
                }
                let crate::EquipmentLocation::Equipped { unit, slot } = item.location else {
                    return None;
                };
                (unit == recipient || Some(unit) == copied).then_some((
                    unit != recipient,
                    slot,
                    item,
                ))
            })
            .collect();
        for unit in std::iter::once(recipient).chain(copied) {
            if let Some(pieces) = self.suit_equipment(unit) {
                items.extend(
                    pieces
                        .into_iter()
                        .enumerate()
                        .map(|(slot, piece)| (unit != recipient, slot, piece)),
                );
            }
        }
        items.sort_by_key(|&(copy, slot, _)| (copy, slot));
        let mut ordered: Vec<_> = items.into_iter().map(|(_, _, item)| item).collect();
        self.append_dice_gear(&mut ordered);
        self.apply_pam_privilege(implant, &mut ordered);
        (ordered, implant)
    }
}

/// 当前成员从投资环境获得的生效数值。每局只有一个实际生效的环境。
#[derive(Debug, PartialEq, Eq)]
pub enum EnvironmentBonus {
    /// 战力提升或战力飙升，按生效顺序保留原始百万分值。身高单独见 [BattleMember::extra_height]。
    Growth(Vec<crate::environment::GrowthGain>),
    /// 人才储备，按持有角色的实际星级读取百分数。
    Reserve(crate::environment::ReserveBoost),
    /// 进化算法，保留层数及累计百分点。
    Evolution(crate::environment::EvolutionBoost),
}

impl RunState {
    fn battle_environment_bonus(&self, id: crate::UnitId) -> Option<EnvironmentBonus> {
        if let Some(gains) = self.growth_gains(id) {
            let gains: Vec<_> = gains
                .iter()
                .copied()
                .filter(|gain| gain.property != crate::environment::GrowthProperty::ExtraHeight)
                .collect();
            return (!gains.is_empty()).then_some(EnvironmentBonus::Growth(gains));
        }
        self.reserve_boost(id)
            .map(EnvironmentBonus::Reserve)
            .or_else(|| {
                self.evolution_boost(id)
                    .filter(|boost| boost.stacks > 0)
                    .map(EnvironmentBonus::Evolution)
            })
    }
}

/// 按实际场格顺序导出的参战成员，装备保留实例及原穿戴者。
#[derive(Debug)]
pub struct BattleMember {
    /// 由该成员触发的主角光环战斗规则。
    pub spotlight: Option<crate::spotlight::BattleSpotlight>,
    /// 当前生效的主角光环编号。包含只提供静态加成的光环。
    pub spotlight_id: Option<crate::spotlight::SpotlightId>,
    /// 普通改件。锁定改件记录在光环战斗规则中。
    pub implant: Option<crate::Equipment>,
    /// 投资、光环和开拓商店对该成员的加成。
    pub investment: MemberBonuses,
    /// 生效羁绊的常驻属性，包含全队部分和借用的成员效果。
    pub trait_bonuses: MemberBonuses,
    /// 来自本局实际环境的加成，与投资策略和光环分别传递。
    pub environment: Option<EnvironmentBonus>,
    pub unit: crate::UnitId,
    pub field: usize,
    pub role: u32,
    pub stars: u8,
    /// 本局贡献的羁绊 S2 编号，按固有、额外、个人选择、星徽槽位的顺序保留首次出现的编号，包含未激活项。
    pub trait_ids: Vec<u32>,
    /// 从师和救世主借用的已激活羁绊。统一读取入口见 [Self::borrowed_traits]。
    pub mentor_traits: Vec<u32>,
    pub equipment: Vec<crate::Equipment>,
    pub extra_height: u32,
    pub silver_wolf_console: Vec<u32>,
}

impl BattleMember {
    /// 开拓改件单独提供常驻属性和触发条件，按本次战斗实际穿戴读取。
    pub fn trailblaze_implant(&self) -> Option<&'static TrailblazeImplant> {
        crate::generated_run_catalog::trailblaze_implant(self.implant?.definition_id)
    }

    /// 穿戴的垃圾袋和金垃圾袋提供的六项属性，独立于投资和环境。
    pub fn trash_bonuses(&self) -> MemberBonuses {
        let bonus = self
            .equipment
            .iter()
            .map(|piece| crate::generated_run_catalog::trash_bonus(piece.definition_id))
            .fold(0u16, u16::saturating_add);
        MemberBonuses {
            front_power: bonus,
            back_power: bonus,
            speed: bonus,
            damage: bonus.into(),
            lucky_chance: bonus,
            lucky_damage: bonus,
            ..MemberBonuses::ZERO
        }
    }

    /// 返回携带来源的战斗光环规则。
    pub fn spotlight_payload(&self) -> Option<crate::spotlight::SpotlightPayload> {
        Some(crate::spotlight::SpotlightPayload {
            holder: self.unit,
            source: self.spotlight_id?,
            rule: self.spotlight?,
        })
    }

    /// 只提供战斗效果的羁绊编号。人数由原始成员贡献决定。
    pub fn borrowed_traits(&self) -> &[u32] {
        &self.mentor_traits
    }
}

/// 结算时同时提交累计计数和本场统计。[BattleStart::required_stats] 有要求时须提供统计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct BattleReport {
    pub counters: BattleCounters,
    pub stats: Option<BattleStats>,
}

/// 本局跨战斗保留的累计值。每项都包含进入本场前已结算的部分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct BattleCounters {
    /// 飞霄实际获得的战勋，星级赠送由战斗另算。
    pub feixiao_merit: u32,
    /// 后台赛飞儿通过消灭敌人积攒的翻飞之币充能。
    pub cipher_coins: u32,
    /// 除战勋与翻飞之币外的角色成长。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub growth: CharacterGrowth,
}

#[derive(Debug)]
pub struct BattleRoster<M = BattleMember> {
    /// 按阿哈星级截取已激活的装备栏，含空位。未激活时为空。
    pub aha_slots: Vec<Option<crate::AhaEquipment>>,
    /// 绑定 S2 编号且已经有成员入住的生效花园。
    pub garden: Option<BattleGarden>,
    /// 已揭晓的剧本、同名加成范围与菜单。剧本的静态增伤已计入成员。
    pub trait_equipment: Option<crate::TraitEquipment>,
    /// 幻月游戏路线、档位、愿力进度与实际商店等级。静态强度和速度已计入成员。
    pub moon_game: Option<crate::MoonGame>,
    /// 开拓银轨生效时的本场列车，撞击倍率由 [TraitRules::train_multiplier] 计算。
    pub train: Option<TrainRules>,
    /// 当前档位提供的召唤力。含伙伴总动员的合计见 [Self::summon_power]。
    pub base_summon_power: u16,
    /// 本场反击王。后台队员提供的增伤和生命已计入该成员的羁绊属性。
    pub counter_king: Option<CounterKing>,
    /// 能量羁绊的充能规则。全队常驻增伤已计入各成员的羁绊属性。
    pub energy: Option<EnergyRules>,
    /// 连击地格和本场触发参数。地格的普攻与战技常驻增伤已计入站位成员。
    pub combo_tiles: Option<crate::ComboTiles>,
    /// 「分解万物」为名单内的两种分解液追加伤害。团队减伤已计入开战加成。
    pub dissolution: Option<&'static Dissolution>,
    /// 场上的特殊单位，包含实际位置和可见装备。
    pub npcs: Vec<crate::Npc>,
    pub members: Vec<M>,
    pub traits: Vec<LineupTrait>,
    /// 梦境交织两位有效舞伴的本场实例。
    pub dance_partners: Option<[crate::UnitId; 2]>,
    /// 当前被任命且仍在前台的巡海游侠。
    pub ranger: Option<crate::UnitId>,
    pub phainon_flame: u32,
    /// 本次尝试开始前已结算的飞霄战勋。
    pub feixiao_merit: u32,
    /// 本次尝试开始前已结算的赛飞儿翻飞之币充能。
    pub cipher_coins: u32,
    /// 从已接受的战果继承的跨场成长。
    pub growth: CharacterGrowth,
    /// 当前花园为后台赛飞儿提供的基础点数。暂离后换位重进时重新计算。
    pub cipher_bonus_coins: u32,
    pub imbibitor_paths: Vec<ImbibitorLunaePath>,
    pub twin_dragons: Option<(crate::UnitId, crate::UnitId)>,
    pub svarog: Vec<u32>,
}

impl MatchSession {
    /// 只允许正在战斗的当前尝试读取本局名单。
    pub fn battle_roster(&self, id: AttemptId) -> Result<BattleRoster, String> {
        let issued = self
            .active_attempt(id)
            .map_err(|_| "stale battle attempt")?;
        self.assemble_roster(issued, |members, _| members)
            .map_err(|e| e.to_string())
    }

    // 先完成依赖整支阵容的羁绊、借用和反击王判定，再按消费方需要导出成员。
    fn assemble_roster<M>(
        &self,
        issued: &BattleStart,
        finish: impl FnOnce(Vec<BattleMember>, Option<&BattleGarden>) -> Vec<M>,
    ) -> Result<BattleRoster<M>, BattleInputError> {
        let run = &self.run;
        let Formation {
            members,
            traits,
            train,
            moon_game,
            trait_equipment,
            garden,
            counter_king,
            combo_tiles,
        } = run.formation(
            &self.rolls,
            Some((issued.enemy_difficulty, self.route.current().kind)),
        )?;
        let upgrades = run.svarog_progress();
        Ok(BattleRoster {
            moon_game,
            trait_equipment,
            members: finish(members, garden.as_ref()),
            aha_slots: run.aha_slots().to_vec(),
            garden,
            train,
            base_summon_power: crate::generated_run_catalog::summon_power(run.s2_tier(200602)),
            counter_king,
            energy: crate::generated_run_catalog::energy_rules(run.s2_tier(200902)),
            combo_tiles,
            dissolution: run.effects.dissolution(),
            npcs: run.npcs().to_vec(),
            traits,
            dance_partners: run.active_trait_units(crate::traits::DANCE),
            ranger: run
                .active_trait_units(crate::traits::RANGER)
                .map(|[target]| target),
            phainon_flame: run.phainon_flame(),
            feixiao_merit: run.feixiao_merit(),
            cipher_coins: run.cipher_coins(),
            growth: run.battle_counters().growth,
            cipher_bonus_coins: run.cipher_bonus_coins(),
            imbibitor_paths: run.checked_imbibitor_paths()?,
            twin_dragons: run.twin_dragons(),
            svarog: if upgrades.active {
                upgrades.enhancements.clone()
            } else {
                Vec::new()
            },
        })
    }
}

struct Formation {
    members: Vec<BattleMember>,
    traits: Vec<LineupTrait>,
    train: Option<TrainRules>,
    moon_game: Option<crate::MoonGame>,
    trait_equipment: Option<crate::TraitEquipment>,
    garden: Option<BattleGarden>,
    counter_king: Option<CounterKing>,
    combo_tiles: Option<crate::ComboTiles>,
}
impl RunState {
    /// 与签发名单共用羁绊、装备、光环、花园计算，跳过随机提拔和战斗条件。
    pub(crate) fn preparation_members(
        &self,
    ) -> Result<(Vec<BattleMember>, Option<BattleGarden>), BattleInputError> {
        let Formation {
            members, garden, ..
        } = self.formation(&BattleRolls::default(), None)?;
        Ok((members, garden))
    }
    fn formation(
        &self,
        rolls: &BattleRolls,
        context: Option<(u64, super::NodeKind)>,
    ) -> Result<Formation, BattleInputError> {
        let run = self;
        let mut train = run.trailblaze_shop().and_then(crate::TrailblazeShop::train);
        let mut members = Vec::new();
        for (field, &occupant) in run.field().iter().enumerate() {
            let Some(id) = occupant else { continue };
            let unit = run.unit(id);
            let role = run
                .battle_role(unit.character)
                .ok_or(BattleInputError::MissingRole { field })?;
            let height = run
                .growth_bonus_micros(id, crate::environment::GrowthProperty::ExtraHeight)
                .unwrap_or(0);
            if !height.is_multiple_of(1_000_000) {
                return Err(BattleInputError::FractionalHeight { field });
            }
            let (equipment, implant) = run.battle_loadout(id, &rolls.gear);
            let promotion = rolls.stars.iter().find(|p| p.unit == id);
            let stars = promotion.map_or(unit.stars, |p| p.stars);
            let mut investment =
                run.member_bonuses(id, stars, &equipment, &rolls.stars, &rolls.gear);
            let active = run.holder_spotlight(id);
            if let (Some(record), Some((difficulty, node))) = (active, context) {
                investment.power = investment
                    .power
                    .saturating_add(record.challenge_power(difficulty));
                investment.lucky_damage = investment
                    .lucky_damage
                    .saturating_add(record.node_lucky_damage(node));
            }
            if let Some(promotion) = promotion {
                investment.power = investment.power.saturating_add(promotion.power);
            }
            if let Some(&(_, power)) = rolls.row_power.iter().find(|&&(unit, _)| unit == id) {
                let value = if field < run.front().len() {
                    &mut investment.front_power
                } else {
                    &mut investment.back_power
                };
                *value = value.saturating_add(power.into());
            }
            let light = active.and_then(|record| run.battle_spotlight(id, record));
            let member = BattleMember {
                spotlight: light.map(|light| light.rule),
                spotlight_id: active.map(|record| record.selected.key()),
                implant,
                mentor_traits: active.map_or_else(Vec::new, |r| run.borrowed_spotlight_traits(r)),
                investment,
                trait_bonuses: MemberBonuses::ZERO,
                environment: run.battle_environment_bonus(id),
                unit: id,
                field,
                role,
                stars,
                trait_ids: run.battle_trait_ids(unit.character),
                equipment,
                silver_wolf_console: run.console_for(id).to_vec(),
                extra_height: u32::try_from(height / 1_000_000)
                    .map_err(|_| BattleInputError::HeightOverflow { field })?,
            };
            if let Some(train) = &mut train
                && let Some(TrailblazeImplant {
                    trigger: ImplantTrigger::SummonTrain { limit, power },
                    ..
                }) = member.trailblaze_implant()
            {
                train.add_track(*limit, 1, *power);
            }
            members.push(member);
        }
        let traits: Vec<_> = (0..run.catalog().trait_count())
            .map(|index| {
                let local = crate::TraitId::from_index(index);
                let status = run.trait_status(local);
                LineupTrait {
                    id: run.catalog().trait_definition(local).s2_id,
                    members: status.members,
                    active_threshold: status.active_threshold,
                }
            })
            .collect();

        crate::traits::apply_trait_properties(&traits, &mut members);
        let combo_tiles = run.combo_tiles();
        if let Some(tiles) = combo_tiles {
            tiles.apply(&mut members);
        }
        run.apply_chamber_bonuses(&mut members);
        let moon_game = run.moon_game();
        if let Some(moon) = moon_game {
            moon.apply(run, &mut members);
        }
        let trait_equipment = run.trait_equipment();
        if let Some(gear) = trait_equipment {
            gear.apply_script_bonuses(&mut members);
        }
        let garden = run.battle_garden(&members);
        let counter_king = crate::traits::select_counter_king(run.s2_tier(200802), &mut members);
        Ok(Formation {
            members,
            traits,
            train,
            moon_game,
            trait_equipment,
            garden,
            counter_king,
            combo_tiles,
        })
    }
}
#[derive(Clone, Debug)]
pub struct MatchSession {
    run: RunState,
    route: RouteProgress,
    // 开战和重开签发的原始参数。暂离保留遭遇分支，结算成功后清除。
    issued: Option<Arc<BattleStart>>,
    rolls: BattleRolls,
    trotter_drops_claimed: bool,
}

impl MatchSession {
    /// 接管标准开局或已进入备战的局面。
    pub fn new(run: RunState, route: RouteProgress) -> Result<Self, WrongRouteStage> {
        route.require_stage(RouteStage::NodeEntered)?;
        route.require_current(&run)?;
        Ok(Self {
            run,
            route,
            issued: None,
            rolls: BattleRolls::default(),
            trotter_drops_claimed: false,
        })
    }

    pub fn run(&self) -> &RunState {
        &self.run
    }
    pub fn route(&self) -> &RouteProgress {
        &self.route
    }

    /// 由调用方传入本次新增的备战毫秒数，返回触发的强制刷新次数。
    /// 限时免费刷新在各节点备战时倒计时。强制刷新仅在奖励节点计时，重开沿用剩余次数。
    pub fn advance_preparation_time(
        &mut self,
        milliseconds: u32,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<u8, WrongRouteStage> {
        self.route.require_stage(RouteStage::NodeEntered)?;
        if self.route.current().kind != super::NodeKind::Reward {
            self.run.elapse_free_refreshes(milliseconds);
            return Ok(0);
        }
        // 一次推进跨过到期点时，先清空到期前累积的次数，再保留后续刷新返还。
        let before = self
            .run
            .refresh_time_left()
            .map_or(milliseconds, |left| left.min(milliseconds));
        let count = self
            .run
            .advance_refresh_timer(before, &mut below)
            .saturating_add(self.run.market_timer(before, &mut below));
        self.run.elapse_free_refreshes(before);
        if milliseconds == before {
            return Ok(count);
        }
        let rest = milliseconds - before;
        Ok(count
            .saturating_add(self.run.advance_refresh_timer(rest, &mut below))
            .saturating_add(self.run.market_timer(rest, &mut below)))
    }
    pub fn preparation(&mut self) -> Result<&mut RunState, WrongRouteStage> {
        self.route.require_stage(RouteStage::NodeEntered)?;
        Ok(&mut self.run)
    }

    fn between_battles(&mut self) -> Option<&mut RunState> {
        match self.route.stage() {
            RouteStage::NodeEntered
            | RouteStage::InvestmentChoice
            | RouteStage::InvestmentGrant
            | RouteStage::QualityInvestmentChoice
            | RouteStage::SupplyChoice => Some(&mut self.run),
            _ => None,
        }
    }
    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[GrantedCrystalReward]>> {
        self.between_battles()?.open_crystal(id)
    }
    /// 用本次掉落提供的品质和内容兑现一次击杀战利品。与开矿使用相同的阶段限制。
    pub fn resolve_loot(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        self.between_battles()?.resolve_loot(drop)
    }
    /// 在可以开矿的阶段补充投资晶矿内容。
    pub fn resolve_investment_crystal(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        self.between_battles()?.resolve_investment_crystal(drop)
    }
    /// 为一次已成功的开矿提供黄晶矿工稀有结果和常规抽取源。
    pub fn resolve_mining(
        &mut self,
        rare: bool,
        below: impl FnMut(usize) -> usize,
    ) -> Option<crate::CrystalQuality> {
        self.between_battles()?.resolve_mining(rare, below)
    }

    /// 备战时用茶歇替代本关奖励战。
    pub fn claim_tea_break(
        &mut self,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.route.claim_tea_break(&mut self.run, drops, below)
    }

    /// 回放追加三选一，校验新候选后扣除指定格的一次刷新。
    pub fn spend_investment_refresh(&mut self, index: usize) -> bool {
        self.route.spend_investment_refresh(index)
    }
    /// 选择可见策略，领取奖励后进入当前节点或继续额外选择。
    pub fn take_investment(
        &mut self,
        options: [crate::InvestmentId; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .take_investment(&mut self.run, options, choice, below)
    }

    /// 选择独家代言的一件进阶装备，下标对应 [RouteProgress::endorsement_options]。
    pub fn take_endorsement(
        &mut self,
        index: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route.take_endorsement(&mut self.run, index, below)
    }

    pub fn complete_investment(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.route.complete_investment(&mut self.run, below)
    }

    /// 确认有固定品质要求的投资。候选身份、刷新与策略生效由调用方处理。
    pub fn complete_quality_investment(
        &mut self,
        qualities: [InvestmentQuality; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .complete_quality_investment(&mut self.run, qualities, choice, below)
    }

    /// 按已知策略和实际计奖持有数完成环境 147 的发放。选择出错时保留待发阶段。
    pub fn take_counted_investment(
        &mut self,
        id: crate::InvestmentId,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .take_counted_investment(&mut self.run, id, owned_count, below)
    }

    /// 外部已发放 147 的策略时，按服务确认的本轮持有数计奖。
    pub fn complete_counted_investment(
        &mut self,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.route
            .complete_counted_investment(&mut self.run, owned_count, below)
    }

    pub fn take_supply(
        &mut self,
        options: &[SupplyOption<'_>],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, TakeSupplyError> {
        self.route
            .take_supply(&mut self.run, options, choice, below)
    }

    /// 为本节点下一次开战、重开或重进指定基础敌人难度。传 None 恢复关卡值。
    /// 本场增减仍照常生效。成功结算后清除覆盖值。
    pub fn set_base_enemy_difficulty(&mut self, difficulty: Option<u64>) {
        self.route.enemy_base = difficulty;
    }

    pub(crate) fn visible_enemy_difficulty(&self) -> u64 {
        self.issued.as_ref().map_or_else(
            || self.enemy_difficulty_for(None).2,
            |issued| issued.enemy_difficulty,
        )
    }

    // 预览和签发都按实际选择的档位计算。奖励升档只改变掉落。
    fn enemy_difficulty_for(&self, encounter: Option<u8>) -> (u64, i16, u64) {
        let node = self.route.current();
        let base_enemy_difficulty = self
            .route
            .enemy_base
            .unwrap_or_else(|| self.run.difficulty_stage().enemy_difficulty());
        let branch = encounter.map_or(0, |grade| self.run.difficulty().encounter_bonus(grade));
        let enemy_difficulty_delta = self
            .run
            .enemy_difficulty_delta(node.kind)
            .saturating_add(branch);
        let enemy_difficulty =
            base_enemy_difficulty.saturating_add_signed(i64::from(enemy_difficulty_delta));
        (
            base_enemy_difficulty,
            enemy_difficulty_delta,
            enemy_difficulty,
        )
    }

    fn enter_battle(&mut self, seed: u64, encounter: Option<u8>) -> BattleStart {
        use rand_chacha::{ChaCha8Rng, rand_core::SeedableRng};
        let mut rng = None;
        let mut below = |n| {
            crate::sampling::below(
                rng.get_or_insert_with(|| ChaCha8Rng::seed_from_u64(seed)),
                n,
            )
        };
        self.run.dispatch(RunEvent::BattleStarted {
            rolls: &mut self.rolls,
            draw: &mut below,
        });
        let start = self.issue(seed, encounter);
        // 暂离后随新种子重抽，直接重开复用本次已签发的掉落。
        self.rolls.kill_loot = crate::simulation::kill_loot(self, &start).map(Arc::new);
        start
    }

    fn issue(&mut self, seed: u64, encounter: Option<u8>) -> BattleStart {
        // 克隆的局面共享上次编号。每次签发从进程内取唯一序号，0 留给开局。
        // 序号仅用于身份校验，无需同步其他内存，也不参与战斗随机过程。
        static NEXT_ATTEMPT: AtomicU64 = AtomicU64::new(1);
        let id = &mut self.run.last_attempt;
        let mut current = NEXT_ATTEMPT.load(Ordering::Relaxed);
        id.number = loop {
            let next = current.checked_add(1).expect("attempt IDs exhausted");
            match NEXT_ATTEMPT.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(number) => break number,
                Err(observed) => current = observed,
            }
        };
        let id = *id;
        self.route.sync_version(&self.run);
        self.trotter_drops_claimed = false;
        let node = self.route.current();
        let (base_enemy_difficulty, enemy_difficulty_delta, enemy_difficulty) =
            self.enemy_difficulty_for(encounter);
        let start = BattleStart {
            id,
            seed,
            fury: node.fury,
            encounter_difficulty: encounter,
            encounter_reward_level: encounter
                .map(|level| level.saturating_add(self.run.effects.node().encounter_upgrade)),
            front_damage: self.run.front_damage(),
            first_slot_hp_bonus: self.run.effects.slot_hp(),
            investment: self
                .run
                .investment_bonuses_with(&self.rolls.stars, &self.rolls.gear),
            required_stats: self.route.required_stats(&self.run),
            temporary_stars: Arc::clone(&self.rolls.stars),
            level_base_attack: LEVEL_BASE_ATTACK[self.route.index],
            opening_enemy_loss: self.run.battle_effects.opening_enemy_loss,
            opening_front_shield: self.run.battle_effects.opening_front_shield,
            base_enemy_difficulty,
            enemy_difficulty_delta,
            enemy_difficulty,
            enemy_stats: crate::EnemyDifficultyStats::lookup(node.plane(), enemy_difficulty),
        };
        self.run.contract_attempt(encounter, &self.rolls.stars);
        self.issued = Some(Arc::new(start.clone()));
        start
    }

    /// 当前普通战斗已完成必选操作且可以消耗免战牌时返回真。
    pub fn can_skip_battle(&self) -> bool {
        self.route.can_skip_battle(&self.run)
    }

    /// 备战完成后用免战牌进入下一节点。
    pub fn skip_battle(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, StartBattleError> {
        self.route.skip_battle(&mut self.run, below)
    }

    /// 奖励战、普通战、遭遇与首领战共用开战入口。校验通过后才取种子。
    pub fn start_battle(
        &mut self,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.start_branch(None, seed)
    }

    fn start_branch(
        &mut self,
        encounter: Option<u8>,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.route
            .require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        if encounter.is_none()
            && self.route.current().kind == super::NodeKind::Encounter
            && self.run.effects.node().extreme_encounters
        {
            return Err(StartBattleError::MissingEncounter);
        }
        self.route.begin_attempt(&self.run)?;
        self.run.close_trailblaze_shop();
        Ok(self.enter_battle(seed(), encounter))
    }

    pub fn restart_battle(&mut self) -> Result<BattleStart, WrongRouteStage> {
        self.route.require_stage(RouteStage::BattleStarted)?;
        let last = self.issued.as_deref().expect("战斗中已有签发参数");
        Ok(self.issue(last.seed, last.encounter_difficulty))
    }

    pub fn leave_battle(&mut self) -> Result<(), WrongRouteStage> {
        self.route.pause_attempt()
    }

    fn check_reposition(&self, a: Position, b: Position) -> Result<(), PositionError> {
        match (self.route.stage(), a, b) {
            (RouteStage::NodeEntered, _, _)
            | (RouteStage::BattlePaused, Position::Field(_), Position::Field(_)) => {
                self.run.check_swap_positions(a, b)
            }
            _ => Err(PositionError::MovementLocked),
        }
    }

    /// 暂离仅允许场内换位，沿用开战时的阵容与羁绊选择。
    pub fn reposition(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        self.check_reposition(a, b)?;
        self.run
            .swap_checked(a, b, self.route.stage() == RouteStage::BattlePaused);
        Ok(())
    }
    pub fn reenter_battle(
        &mut self,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.route
            .require_stage(RouteStage::BattlePaused)
            .map_err(StartBattleError::WrongStage)?;
        self.route.begin_attempt(&self.run)?;
        let encounter = self
            .issued
            .as_deref()
            .expect("暂离保留签发参数")
            .encounter_difficulty;
        Ok(self.enter_battle(seed(), encounter))
    }

    /// 组装前、读取词缀与结算前统一检查当前会话阶段和回执编号。
    pub fn require_attempt(&self, id: AttemptId) -> Result<(), FinishNodeError> {
        self.active_attempt(id).map(|_| ())
    }

    pub(crate) fn active_attempt(&self, id: AttemptId) -> Result<&BattleStart, FinishNodeError> {
        self.issued
            .as_deref()
            .filter(|start| {
                self.route.stage() == RouteStage::BattleStarted
                    && start.id == id
                    && self.run.last_attempt == id
            })
            .ok_or(FinishNodeError::StaleAttempt)
    }

    /// 在生成奖励前核销本次尝试的整批扑满掉落。
    pub fn claim_trotter_drops(&mut self, id: AttemptId) -> Result<(), &'static str> {
        self.require_attempt(id)
            .map_err(|_| "stale battle attempt")?;
        if self.trotter_drops_claimed {
            return Err("trotter drops already claimed");
        }
        self.trotter_drops_claimed = true;
        Ok(())
    }

    /// 只为当前尝试返回仍生效的敌人词缀 ID。
    pub fn battle_affixes(&self, id: AttemptId) -> Result<Option<&[u32]>, FinishNodeError> {
        self.require_attempt(id)?;
        Ok(self.run.enemy_affixes())
    }

    /// 录入飞霄战勋总数，其他计数沿用此前记录。完整战果使用 [Self::finish_battle_with_counters]。
    pub fn finish_battle_with_merit(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        merit: u32,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        let counters = BattleCounters {
            feixiao_merit: merit,
            ..self.run.battle_counters
        };
        self.finish_battle_with_counters(id, result, progress, counters, drops, below)
    }

    /// 结算最终尝试的战果和角色累计值。仅当对应的玩法形态参战时允许增加。
    /// 校验通过后在推进路线前写回，奖励战获得的充能计入紧接着的首领奖励。
    pub fn finish_battle_with_counters(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        counters: BattleCounters,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_battle_with_report(
            id,
            result,
            progress,
            BattleReport {
                counters,
                stats: None,
            },
            drops,
            below,
        )
    }

    fn check_report(
        &self,
        id: AttemptId,
        result: NodeResult,
        report: BattleReport,
    ) -> Result<(), FinishNodeError> {
        let start = self.active_attempt(id)?;
        if let Some(stats) = report.stats {
            if self
                .rolls
                .kill_loot
                .as_ref()
                .is_some_and(|plan| stats.kills > plan.enemies)
            {
                return Err(FinishNodeError::InvalidOutcome);
            }
            // 控制台可以替换词缀刺客。无签发名单的手工回放仍按词缀检查。
            if stats.assassin_attacks != 0
                && self.lineup(start).is_some_and(|group| {
                    !group
                        .members
                        .iter()
                        .any(|m| m.monster == crate::opponents::SQUAD_ASSASSIN_MONSTER)
                })
            {
                return Err(FinishNodeError::InvalidOutcome);
            }
        }
        report.counters.check(&self.run, result)
    }

    /// 同一次提交核对尝试编号、跨战斗计数及本场统计，通过后才发奖。
    pub fn finish_battle_with_report(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.check_report(id, result, report)?;
        let settled = self.route.finish_attempt(
            &mut self.run,
            (result, progress),
            report,
            self.rolls.kill_loot.as_deref(),
            drops,
            below,
        )?;
        self.issued = None;
        self.rolls = BattleRolls::default();
        self.run.refresh_companion();
        Ok(settled)
    }

    /// 沿用上次累计值。投资要求本场统计时返回 [FinishNodeError::MissingBattleStats]。
    /// 保留当前尝试和掉落，可用 [Self::finish_battle_with_report] 补交。
    pub fn finish_battle(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_battle_with_counters(
            id,
            result,
            progress,
            self.run.battle_counters,
            drops,
            below,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CrystalQuality, CrystalReward, Health};
    use Position::*;

    #[test]
    fn temporary_reduction_selects_the_table_before_battle() {
        for (progress, reduction, expected) in [(181, 0, 301), (181, 1, 300), (1, 80, 0)] {
            let mut run = crate::tests::state();
            crate::tests::place_front(&mut run);
            run.set_health(Health {
                current: 100,
                maximum: 100,
            });
            assert!(run.set_difficulty_stage(crate::Difficulty::A8.stage(progress).unwrap()));
            run.battle_effects.reduction = reduction;
            let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
            let first = game.start_battle(|| 42).unwrap();
            assert_eq!(first.enemy_difficulty, expected);
            assert_eq!(
                first.enemy_stats,
                crate::EnemyDifficultyStats::for_plane(1, expected)
            );
            assert_eq!(
                game.restart_battle().unwrap().enemy_stats,
                first.enemy_stats
            );
        }
    }

    #[test]
    fn extended_a8_level_reaches_battle_and_restart() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let stage = crate::Difficulty::A8
            .stage(21)
            .expect("valid extended stage");
        assert!(run.set_difficulty_stage(stage));
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let first = game.start_battle(|| 42).unwrap();
        assert_eq!(first.base_enemy_difficulty, 93);
        assert_eq!(first.enemy_difficulty_delta, 0);
        let restart = game.restart_battle().unwrap();
        assert_eq!(restart.base_enemy_difficulty, 93);
        game.set_base_enemy_difficulty(Some(301));
        assert_eq!(game.restart_battle().unwrap().enemy_difficulty, 301);
        game.leave_battle().unwrap();
        game.set_base_enemy_difficulty(Some(300));
        let retry = game.reenter_battle(|| 43).unwrap();
        assert_eq!(
            retry.enemy_stats,
            crate::EnemyDifficultyStats::for_plane(1, 300)
        );
        game.finish_battle(retry.id, NodeResult::Win, 1.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.start_battle(|| 44).unwrap().base_enemy_difficulty, 93);
    }

    #[test]
    fn restart_and_reentry_only_settle_the_final_attempt() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        run.set_coins(29);
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let old = game.start_battle(|| 42).unwrap();
        assert!(game.preparation().is_err());
        assert_eq!(
            game.reposition(Field(0), Bench(0)),
            Err(PositionError::MovementLocked)
        );
        let restart = game.restart_battle().unwrap();
        assert_eq!(old.seed, restart.seed);
        assert_ne!(old.id, restart.id);
        let mut drops = vec![CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [CrystalReward::Coins(3)].into(),
        }];
        let stale = |game: &mut MatchSession, id, drops: &mut Vec<CrystalDrop>| {
            assert_eq!(
                game.finish_battle(id, NodeResult::Loss, 0.0, drops, |_| unreachable!()),
                Err(FinishNodeError::StaleAttempt)
            );
            assert_eq!(drops.len(), 1);
        };
        stale(&mut game, old.id, &mut drops);
        game.leave_battle().unwrap();
        stale(&mut game, restart.id, &mut drops);
        assert!(game.preparation().is_err());
        assert_eq!(
            game.reposition(Field(0), Bench(0)),
            Err(PositionError::MovementLocked)
        );
        let current = game.reenter_battle(|| 88).unwrap();
        assert_eq!(current.seed, 88);
        stale(&mut game, restart.id, &mut drops);
        assert_eq!(
            game.finish_battle(current.id, NodeResult::Win, 101.0, &mut drops, |_| 0),
            Err(FinishNodeError::InvalidProgress)
        );
        assert_eq!(game.route().stage(), RouteStage::BattleStarted);
        assert_eq!(game.run().coins(), 29);
        assert_eq!(game.run().pending_crystals().len(), 0);
        let mut final_drops = vec![CrystalDrop {
            quality: CrystalQuality::Gold,
            contents: [CrystalReward::Coins(7)].into(),
        }];
        let (paid, _) = game
            .finish_battle(current.id, NodeResult::Win, 100.0, &mut final_drops, |_| 0)
            .unwrap();
        assert_eq!(paid.gold.interest, 2);
        assert!(final_drops.is_empty());
        stale(&mut game, current.id, &mut drops);
        let (id, quality) = game.run().pending_crystals().next().unwrap();
        assert_eq!(quality, CrystalQuality::Gold);
        let second = game.start_battle(|| 3).unwrap();
        assert!(game.open_crystal(id).is_none());
        game.finish_battle(second.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
        let before = game.run().coins();
        game.open_crystal(id).unwrap();
        assert_eq!(game.run().coins(), before + 7);
        game.complete_investment(|_| 0).unwrap();
        let first = game.start_battle(|| 5).unwrap();
        let retry = game.restart_battle().unwrap();
        stale(&mut game, first.id, &mut drops);
        assert_eq!(game.run().health().current, 100);
        game.finish_battle(retry.id, NodeResult::Loss, 50.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().health().current, 90);
        assert_eq!(game.route().current().id, "1-4");
        game.preparation().unwrap().set_shop_locked(true);
        let battle = game.start_battle(|| 9).unwrap();
        game.finish_battle(
            battle.id,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
        assert!(game.run().shop_locked());
        assert!(game.preparation().is_err());
        let supply = SupplyOption {
            character: crate::tests::character(0),
            equipment: &[10],
        };
        game.take_supply(&[supply], 0, |_| unreachable!()).unwrap();
        assert_eq!(game.route().current().id, "1-6");
        assert!(!game.run().shop_locked());
        assert_eq!(game.run().equipment()[0].definition_id, 10);
        assert!(game.preparation().is_ok());
    }

    #[test]
    fn restarting_every_battle_grants_one_drop_per_battle_across_three_planes() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let supply = [SupplyOption {
            character: crate::tests::character(0),
            equipment: &[10],
        }];
        for node in crate::route::ROUTE {
            assert_eq!(game.route().current(), node);
            match game.route().stage() {
                RouteStage::SupplyChoice => {
                    game.take_supply(&supply, 0, |_| 0).unwrap();
                    continue;
                }
                RouteStage::InvestmentChoice => {
                    game.complete_investment(|_| 0).unwrap();
                }
                stage => assert_eq!(stage, RouteStage::NodeEntered),
            }
            let first = game.start_battle(|| 42).unwrap();
            let retry = game.restart_battle().unwrap();
            let mut drops = vec![CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: [CrystalReward::Coins(1)].into(),
            }];
            assert_eq!(
                game.finish_battle(
                    first.id,
                    NodeResult::Loss,
                    0.0,
                    &mut drops,
                    |_| unreachable!()
                ),
                Err(FinishNodeError::StaleAttempt)
            );
            game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut drops, |_| 0)
                .unwrap();
        }
        assert_eq!(game.route().stage(), RouteStage::Finished);
        assert_eq!(game.run().health().current, 100);
        assert_eq!(game.run().pending_crystals().len(), 20);
    }
}
