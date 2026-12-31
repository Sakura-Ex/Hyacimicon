//! 从同一次签发组装敌人、队伍与成员。静态修正合并到成员，动态触发保留规则。
use super::{
    AttemptId, BattleGarden, BattleMember, BattleRoster, BattleStart, DamageReduction,
    EnvironmentBonus, ImplantTrigger, InvestmentBonuses, MatchSession, MemberBonuses, ReportNeeds,
};
use crate::{
    CharacterCost, EnemyDifficultyStats, Equipment, S2RoleId, UnitId, environment::GrowthGain,
    route::NodeKind, spotlight::SpotlightPayload,
};
use currency_wars_rules::DamagePercent;

/// 战斗输入组装失败的原因。场格下标从零开始。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleInputError {
    StaleAttempt,
    MissingRole { field: usize },
    FractionalHeight { field: usize },
    HeightOverflow { field: usize },
    UnregisteredImbibitor,
    MissingImbibitorChoice,
}

impl std::fmt::Display for BattleInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleAttempt => f.write_str("stale battle attempt"),
            Self::MissingRole { field } => write!(f, "missing S2 role for field {field}"),
            Self::FractionalHeight { field } => write!(f, "fractional height for field {field}"),
            Self::HeightOverflow { .. } => f.write_str("height overflow"),
            Self::UnregisteredImbibitor => {
                f.write_str("register Imbibitor Lunae traits before battle")
            }
            Self::MissingImbibitorChoice => {
                f.write_str("choose an Imbibitor Lunae trait before battle")
            }
        }
    }
}
impl std::error::Error for BattleInputError {}

/// 银狼 LV.999 控制台对本关敌人的修正。两个值均为整数百分比。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SilverWolfEffects {
    /// 已经命中本节点的削弱。三星改件的全局削弱优先。
    pub weakening_percent: u8,
    /// 各实例的替换概率。签发后的实际结果见 [crate::opponents::EnemyLineup::console_trotters]。
    pub trotter_percent: u8,
}

impl SilverWolfEffects {
    pub(crate) fn at(run: &crate::RunState, node: crate::route::RouteNode) -> Self {
        Self {
            weakening_percent: run.weakening_at(node.key),
            trotter_percent: run.silver_wolf_trotter_percent(node.kind),
        }
    }
}

// GridFightLevelBaseValue。与生成的 LEVEL_BASE_ATTACK 共用 23 个节点下标。
const HP_COUNTER: [(u32, u32); crate::route::ROUTE.len()] = [
    (16000, 4000),
    (16000, 4000),
    (16000, 4000),
    (17000, 4400),
    (18000, 4800),
    (18000, 4800),
    (19000, 5200),
    (19000, 5200),
    (20000, 5600),
    (24000, 6000),
    (25000, 6400),
    (26000, 6800),
    (26000, 6800),
    (27000, 7200),
    (27000, 7200),
    (28000, 7600),
    (32000, 8000),
    (33000, 8400),
    (34000, 8800),
    (34000, 8800),
    (35000, 9200),
    (35000, 9200),
    (36000, 9600),
];

/// 一次已签发战斗的完整运营输入。所有数值均来自同一份战斗参数和同一局面。
#[derive(Debug)]
pub struct BattleInput {
    /// 提交战报时必须回传此编号。
    pub id: AttemptId,
    pub seed: u64,
    /// 位面和位面内节点序号均从一开始。
    pub plane: u8,
    pub node: u8,
    /// 敌人配置对应的原始路线模板。周天鸽调换节点后，位面内序号可能与 `node` 不同。
    /// 关卡基础值、商店和入场事件按实际格子 `(plane, node)` 结算。
    pub template: crate::route::NodeId,
    pub kind: NodeKind,
    /// 狂化、弱化及恶意狂化的额外属性由战斗扩展结合 affixes 处理。
    pub fury: crate::route::NodeFury,
    /// 本局选定的小难度。用它的大难度查询进度线和基础复活惩罚。
    pub stage: crate::DifficultyStage,
    pub level_base_attack: u32,
    /// 与攻击同一行的两列原值。各项职级倍率见 [crate::DifficultyStage::level_ratios]。
    pub level_base_hp: u32,
    pub level_base_counter: u32,
    pub encounter_difficulty: Option<u8>,
    pub encounter_reward_level: Option<u8>,
    /// 已计入所有修正的敌人难度。
    pub enemy_difficulty: u64,
    /// 超出可表示的生命倍率时为 None。
    pub enemy_stats: Option<EnemyDifficultyStats>,
    /// 未提供词缀数据为 None，已全部禁用为 Some(空列表)。
    pub affixes: Option<Vec<u32>>,
    /// 4026「库藏生锈」本场生效的层数，最多十层。
    pub rust_stacks: u8,
    /// 当前上阵人数上限，含已生效的人口修正。少女乐队等规则读取此值。
    pub population_limit: usize,
    /// 用于战斗中追踪小队生命变化。最终结算按本次尝试回传的命中次数扣血。
    pub squad_health: crate::Health,
    /// 仅供战斗扩展使用。结算时返回实际触发的编号。
    pub drop_rules: Vec<crate::simulation::DropRule>,
    /// 仅按已观察的击败数提供给战斗决策。
    pub(crate) kill_drops: Vec<crate::simulation::InvestmentDrop>,
    /// 未提供敌方计划的底层回放返回 None。
    pub opponents: Option<crate::opponents::EnemyLineup>,
    /// 开局被吸星魔王禁用的词缀数。仅当吸星魔王仍在生效列表中时用于计算首领强化。
    pub absorbed_affixes: usize,
    /// 伙伴效果编号供货币战争扩展解析。
    pub companion: Option<crate::companion::Companion>,
    /// 场上穿戴的坍缩奇点，按实例号匹配名单中的 353005。战斗端按本场数值应用一次。
    pub singularity: Option<crate::companion::Singularity>,
    /// 当前节点生效的控制台规则。成员携带的改件编号仍保留在名单中。
    pub silver_wolf: SilverWolfEffects,
    pub opening_enemy_loss: u16,
    pub opening_front_shield: u16,
    /// 入战、实时、命中、阿哈和羁绊规则。已合入各成员的常驻字段为零。
    pub rules: InvestmentBonuses,
    /// 成员属性已经包括花园、羁绊和开拓改件的常驻部分。
    pub roster: BattleRoster<BattleUnitInput>,
    /// 战斗结算所需的额外统计。
    pub required_stats: ReportNeeds,
}

/// 角色的开战数据。保留实际场格，临时提拔和换装已经生效。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleUnitInput {
    pub unit: UnitId,
    pub field: usize,
    /// 本场角色形态和实际费用。七费阿哈保留七费。
    pub role: S2RoleId,
    pub cost: CharacterCost,
    pub stars: u8,
    /// 运营端可合并的常驻加成。基础属性、单件装备自身规则和战斗内触发由战斗端处理。
    pub bonuses: MemberBonuses,
    /// 当前场格的最终造成和受到伤害倍率，独立于普通增伤。
    pub damage_multiplier: DamagePercent,
    /// 战力提升、战力飙升的原始属性增量，按属性与乘区保留百万分值。身高另列。
    pub growth: Vec<GrowthGain>,
    pub extra_height: u32,
    /// 已计入羁绊人数的成员身份和额外借用的效果。
    pub trait_ids: Vec<u32>,
    pub borrowed_traits: Vec<u32>,
    /// 实际生效的装备，保留实例和穿戴者。垃圾袋常驻加成已计入 bonuses。
    pub equipment: Vec<Equipment>,
    /// 普通改件。光环锁定改件跟随 spotlight。
    pub implant: Option<Equipment>,
    /// 列车光轨上限和临时特权装备已在组装时处理。
    pub implant_trigger: Option<ImplantTrigger>,
    /// 本场生效的主角光环，包括已把全部属性并入面板的光环。
    pub spotlight_id: Option<crate::spotlight::SpotlightId>,
    /// 需要战斗端处理的触发规则。
    pub spotlight: Option<SpotlightPayload>,
    pub silver_wolf_console: Vec<u32>,
}

/// 能量等羁绊在两种名单上共用的成员身份。借用者享受加成，羁绊人数以运营侧为准。
pub trait TraitRecipient {
    fn unit_id(&self) -> UnitId;
    fn receives_trait(&self, id: u32) -> bool;
}

impl TraitRecipient for BattleMember {
    fn unit_id(&self) -> UnitId {
        self.unit
    }
    fn receives_trait(&self, id: u32) -> bool {
        BattleMember::receives_trait(self, id)
    }
}

impl TraitRecipient for BattleUnitInput {
    fn unit_id(&self) -> UnitId {
        self.unit
    }
    fn receives_trait(&self, id: u32) -> bool {
        self.trait_ids.contains(&id) || self.borrowed_traits.contains(&id)
    }
}

// 显式拆分每个字段。增加队伍规则时需指定其结算位置。
fn split_bonuses(source: InvestmentBonuses) -> (MemberBonuses, InvestmentBonuses) {
    let InvestmentBonuses {
        team_power,
        speed,
        damage_reduction,
        front_power,
        back_power,
        hp,
        damage,
        lucky_chance,
        lucky_damage,
        aha_damage,
        entry,
        power,
        mut hit,
        traits,
    } = source;
    // 原规则在 u8 内对常驻与延迟增伤做饱和加法。拆出常驻部分后保留同一上限。
    hit.delayed_damage = hit.delayed_damage.min(u8::MAX - damage);
    let fixed = MemberBonuses {
        power: team_power,
        speed,
        damage_reduction,
        front_power,
        back_power,
        hp,
        damage: damage.into(),
        lucky_chance,
        lucky_damage,
        ..MemberBonuses::ZERO
    };
    let rules = InvestmentBonuses {
        aha_damage,
        entry,
        power,
        hit,
        traits,
        ..Default::default()
    };
    (fixed, rules)
}

impl BattleMember {
    fn resolve(
        self,
        start: &BattleStart,
        team: MemberBonuses,
        garden: Option<&BattleGarden>,
        cost: CharacterCost,
    ) -> BattleUnitInput {
        let mut bonuses = team.saturating_add(self.local_bonuses(garden));
        if self.field == 0 {
            bonuses.hp = bonuses.hp.saturating_add(start.first_slot_hp_bonus.into());
        }
        let spotlight = self.spotlight_payload();
        let implant_trigger = self.trailblaze_implant().map(|piece| piece.trigger);
        let mut growth = Vec::new();
        match self.environment {
            Some(EnvironmentBonus::Reserve(boost)) => {
                bonuses.speed = bonuses.speed.saturating_add(boost.speed_percent.into());
                bonuses.damage = bonuses.damage.saturating_add(boost.damage_percent.into());
            }
            Some(EnvironmentBonus::Evolution(boost)) => {
                bonuses.add_power_percent(boost.front_and_back_percent);
                bonuses.damage_reduction =
                    bonuses
                        .damage_reduction
                        .combine(DamageReduction::from_percent(
                            boost.damage_reduction_percent,
                        ));
            }
            Some(EnvironmentBonus::Growth(gains)) => growth = gains,
            None => {}
        }
        BattleUnitInput {
            unit: self.unit,
            field: self.field,
            role: S2RoleId(self.role),
            cost,
            stars: self.stars,
            bonuses,
            damage_multiplier: start.front_damage.at(self.field),
            growth,
            extra_height: self.extra_height,
            trait_ids: self.trait_ids,
            borrowed_traits: self.mentor_traits,
            equipment: self.equipment,
            implant: self.implant,
            implant_trigger,
            spotlight_id: self.spotlight_id,
            spotlight,
            silver_wolf_console: self.silver_wolf_console,
        }
    }
}

impl MatchSession {
    /// 按当前尝试编号提取完整战斗输入。重开、暂离、结算后旧编号立即失效。
    /// 后续使用 [BattleInput::rules] 处理动态效果，并将最终战果连同 [BattleInput::id] 交回运营。
    ///
    /// ```
    /// use run_core::{
    ///     session::{ActionResult, BattleInputError},
    ///     simulation::{Operation, RunSession},
    /// };
    /// let mut game = RunSession::new(42);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// let result = game.submit(game.decision().0, Operation::Start).unwrap();
    /// let ActionResult::Battle(start) = result else { unreachable!() };
    /// let input = game.game().unwrap().battle_input(start.id).unwrap();
    /// assert_eq!(input.seed, start.seed);
    /// assert!(!input.roster.members.is_empty());
    /// game.submit(game.decision().0, Operation::Restart).unwrap();
    /// let error = game.game().unwrap().battle_input(input.id).unwrap_err();
    /// assert_eq!(error, BattleInputError::StaleAttempt);
    /// ```
    pub fn battle_input(&self, id: AttemptId) -> Result<BattleInput, BattleInputError> {
        let start = self
            .active_attempt(id)
            .map_err(|_| BattleInputError::StaleAttempt)?;
        let (team, rules) = split_bonuses(start.investment);
        let roster = self.assemble_roster(start, |members, garden| {
            members
                .into_iter()
                .map(|member| {
                    let cost = self.run.actual_cost(self.run.unit(member.unit).character);
                    member.resolve(start, team, garden, cost)
                })
                .collect()
        })?;
        let node = self.route.current();
        let opponents = self.lineup(start);
        Ok(BattleInput {
            id,
            seed: start.seed,
            plane: node.plane(),
            node: node.key.1,
            template: self.route.current_template(),
            kind: node.kind,
            fury: start.fury,
            stage: self.run.difficulty_stage(),
            rust_stacks: self.run.rust_stacks(),
            population_limit: self.run.population_limit(),
            squad_health: self.run.health(),
            level_base_attack: start.level_base_attack,
            level_base_hp: HP_COUNTER[self.route.index].0,
            level_base_counter: HP_COUNTER[self.route.index].1,
            encounter_difficulty: start.encounter_difficulty,
            encounter_reward_level: start.encounter_reward_level,
            enemy_difficulty: start.enemy_difficulty,
            enemy_stats: start.enemy_stats,
            affixes: self.run.enemy_affixes().map(<[u32]>::to_vec),
            companion: self.run.companion.active,
            singularity: self.run.battle_singularity(),
            absorbed_affixes: self.run.absorbed_enemy_affixes().len(),
            kill_drops: self
                .rolls
                .kill_loot
                .iter()
                .flat_map(|plan| &plan.crystals)
                .map(|&(kill, ref drop)| crate::simulation::InvestmentDrop {
                    kill,
                    quality: drop.quality,
                })
                .collect(),
            drop_rules: crate::simulation::battle_loot(self, start, opponents.as_ref())
                .into_iter()
                .map(|(rule, _)| rule)
                .collect(),
            opponents,
            silver_wolf: SilverWolfEffects::at(&self.run, node),
            opening_enemy_loss: start.opening_enemy_loss,
            opening_front_shield: start.opening_front_shield,
            rules,
            roster,
            required_stats: start.required_stats,
        })
    }
}

impl crate::session::MatchSession {
    pub(crate) fn lineup(
        &self,
        start: &crate::session::BattleStart,
    ) -> Option<crate::opponents::EnemyLineup> {
        let mut lineup = self.lineup_for(start.encounter_difficulty)?;
        let percent = self
            .run
            .silver_wolf_trotter_percent(self.route.current().kind);
        if percent != 0 {
            let final_reward = self.route.current_template() == crate::route::NodeId(3, 6);
            crate::simulation::roll_console(&mut lineup, start.seed, percent, final_reward);
        }
        Some(lineup)
    }

    pub(crate) fn lineup_for(&self, level: Option<u8>) -> Option<crate::opponents::EnemyLineup> {
        let node = self.route.current();
        let mut lineup = self.route.opponents.as_ref().and_then(|plan| {
            plan.lineup(
                self.route.template_index(self.route.index),
                node,
                level,
                self.route.trotter_encounter().map(|t| t.theme),
                self.run.enemy_affixes().unwrap_or_default(),
                self.run.companion.hacked_trotter,
            )
        })?;
        if self.run.difficulty() == crate::Difficulty::A0 {
            for member in &mut lineup.members {
                member.stars = 1;
            }
        } else if self.run.companion.lower_stars {
            for member in &mut lineup.members {
                member.stars = member.stars.saturating_sub(1).max(1);
            }
        }
        Some(lineup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{EntryRules, HitRules, PowerRules};

    #[test]
    fn aggregation_preserves_luck_mitigation_and_saturation() {
        let source = InvestmentBonuses {
            team_power: 12,
            front_power: 7,
            back_power: 22,
            hp: 16,
            lucky_chance: 40,
            lucky_damage: 20,
            damage_reduction: DamageReduction::from_percent(20),
            damage: 250,
            aha_damage: 30,
            entry: EntryRules {
                full_lucky_damage: 35,
                ..Default::default()
            },
            hit: HitRules {
                delay_av: 40,
                delayed_damage: 12,
                ..Default::default()
            },
            power: PowerRules {
                leader_power: 13,
                ..Default::default()
            },
            ..Default::default()
        };
        let (fixed, rules) = split_bonuses(source);
        let member = fixed.saturating_add(MemberBonuses {
            damage_reduction: DamageReduction::from_percent(10),
            lucky_chance: 50,
            lucky_damage: 15,
            power: 11,
            power_basis_points: 50,
            ..MemberBonuses::ZERO
        });
        assert_eq!(
            (member.front_power, member.back_power, member.hp),
            (7, 22, 16)
        );
        assert_eq!((member.power, member.power_basis_points), (23, 50));
        assert_eq!(rules.power_at(100., true), 13);
        assert_eq!(rules.aha_damage, 30);
        assert_eq!(
            rules
                .effective_reduction(member, DamageReduction::ZERO)
                .percent(),
            28.
        );
        assert_eq!(rules.lucky_damage_on_entry(member, 9.), 35);
        assert_eq!(rules.lucky_damage_on_entry(member, 10.), 70);
        assert_eq!(member.damage + u32::from(rules.damage_at(39.)), 250);
        assert_eq!(member.damage + u32::from(rules.damage_at(40.)), 255);
    }

    #[test]
    fn evolution_power_saturates_across_the_whole_and_fractional_parts() {
        use crate::{Position, Unit, environment::EvolutionBoost};
        let mut run = crate::simulation::s2_fixture();
        let id = run.insert_unit(Unit {
            character: run.catalog().s2_character(100402).unwrap(),
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(id)).unwrap();
        let mut session = MatchSession::new(run, crate::route::RouteProgress::default()).unwrap();
        let start = session.start_battle(|| 123).unwrap();
        for (power, expected) in [(u16::MAX - 4, 50), (u16::MAX - 3, 99), (u16::MAX, 99)] {
            let mut member = session.battle_roster(start.id).unwrap().members.remove(0);
            member.environment = Some(EnvironmentBonus::Evolution(EvolutionBoost {
                stacks: 1,
                front_and_back_percent: 4,
                damage_reduction_percent: 2,
            }));
            let team = MemberBonuses {
                power,
                power_basis_points: 50,
                ..MemberBonuses::ZERO
            };
            let result = member
                .resolve(&start, team, None, CharacterCost::ONE)
                .bonuses;
            assert_eq!(
                (result.power, result.power_basis_points),
                (u16::MAX, expected)
            );
            assert_eq!(result.damage_reduction, DamageReduction::from_percent(2));
        }
    }

    #[test]
    fn incomplete_catalog_is_a_typed_input_error_and_preserves_attempt() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        let mut session = MatchSession::new(run, crate::route::RouteProgress::default()).unwrap();
        let id = session.start_battle(|| 123).unwrap().id;
        assert_eq!(
            session.battle_input(id).unwrap_err(),
            BattleInputError::MissingRole { field: 0 }
        );
        assert_eq!(session.require_attempt(id), Ok(()));
    }
}
