//! 按实际场格汇总战斗装备与阵容，备战预览和正式尝试共用组装顺序。
use super::*;
use currency_wars_rules::{ImbibitorLunaePath, LineupTrait};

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

/// 按实际场格顺序导出的参战成员，装备保留实例及原穿戴者。
#[derive(Debug)]
pub struct BattleMember {
    /// 由该成员触发的主角光环战斗规则。
    pub spotlight: Option<crate::spotlight::BattleSpotlight>,
    /// 当前生效的主角光环编号。包含只提供静态加成的光环。
    pub spotlight_id: Option<crate::spotlight::SpotlightId>,
    /// 普通改件。锁定改件记录在光环战斗规则中。
    pub implant: Option<crate::items::Equipment>,
    /// 投资、光环和开拓商店对该成员的加成。
    pub investment: MemberBonuses,
    /// 生效羁绊的常驻属性，包含全队部分和借用的成员效果。
    pub trait_bonuses: MemberBonuses,
    /// 来自本局实际环境的加成，与投资策略和光环分别传递。
    pub environment: Option<EnvironmentBonus>,
    /// 运营局面中签发给这张角色牌的实例编号。
    pub unit: crate::UnitId,
    /// 本场实际场格的零基下标，名单压缩空位后仍保留原值。
    pub field: usize,
    /// 按当前形态解析得到的 S2 战斗角色编号。
    pub role: u32,
    /// 本次实际参战星级，已合并临时提拔。
    pub stars: u8,
    /// 本局贡献的羁绊 S2 编号，按固有、额外、个人选择、星徽槽位的顺序保留首次出现的编号，包含未激活项。
    pub trait_ids: Vec<u32>,
    /// 从师和救世主借用的已激活羁绊。统一读取入口见 [Self::borrowed_traits]。
    pub mentor_traits: Vec<u32>,
    /// 该成员享受的普通装备，含有效的临时替换与共享效果。共享件保留原穿戴者。
    pub equipment: Vec<crate::items::Equipment>,
    /// 累计成长折算出的整数身高增量。
    pub extra_height: u32,
    /// 本场作用于该成员的独立控制台改件编号。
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

/// 同一场战斗的成员与队伍规则。简要名单用 [`BattleMember`]，完整战斗输入用 [`crate::route::session::BattleUnitInput`]。按成员实际场格或实例建立战斗映射。
#[derive(Debug)]
pub struct BattleRoster<M = BattleMember> {
    /// 按阿哈星级截取已激活的装备栏，含空位。未激活时为空。
    pub aha_slots: Vec<Option<crate::items::AhaEquipment>>,
    /// 绑定 S2 编号且已经有成员入住的生效花园。
    pub garden: Option<BattleGarden>,
    /// 已揭晓的剧本、同名加成范围与菜单。剧本的静态增伤已计入成员。
    pub trait_equipment: Option<crate::items::TraitEquipment>,
    /// 幻月游戏路线、档位、愿力进度与实际商店等级。静态强度和速度已计入成员。
    pub moon_game: Option<crate::traits::MoonGame>,
    /// 开拓银轨生效时的本场列车，撞击倍率由 [TraitRules::train_multiplier] 计算。
    pub train: Option<TrainRules>,
    /// 当前档位提供的召唤力。含伙伴总动员的合计见 [Self::summon_power]。
    pub base_summon_power: u16,
    /// 本场反击王。后台队员提供的增伤和生命已计入该成员的羁绊属性。
    pub counter_king: Option<CounterKing>,
    /// 能量羁绊的充能规则。全队常驻增伤已计入各成员的羁绊属性。
    pub energy: Option<EnergyRules>,
    /// 连击地格和本场触发参数。地格的普攻与战技常驻增伤已计入站位成员。
    pub combo_tiles: Option<crate::traits::ComboTiles>,
    /// 「分解万物」为名单内的两种分解液追加伤害。团队减伤已计入开战加成。
    pub dissolution: Option<&'static Dissolution>,
    /// 场上的特殊单位，包含实际位置和可见装备。
    pub npcs: Vec<crate::board::Npc>,
    /// 按实际场格升序排列的上阵成员，跳过空位。
    pub members: Vec<M>,
    /// 运营端已结算的羁绊人数与生效档位。借用效果单独保存在成员上。
    pub traits: Vec<LineupTrait>,
    /// 梦境交织两位有效舞伴的本场实例。
    pub dance_partners: Option<[crate::UnitId; 2]>,
    /// 当前被任命且仍在前台的巡海游侠。
    pub ranger: Option<crate::UnitId>,
    /// 本场开始前已积累的白厄永久薪火，战斗内转化另计。
    pub phainon_flame: u32,
    /// 本次尝试开始前已结算的飞霄战勋。
    pub feixiao_merit: u32,
    /// 本次尝试开始前已结算的赛飞儿翻飞之币充能。
    pub cipher_coins: u32,
    /// 从已接受的战果继承的跨场成长。
    pub growth: CharacterGrowth,
    /// 当前花园为后台赛飞儿提供的基础点数。暂离后换位重进时重新计算。
    pub cipher_bonus_coins: u32,
    /// 饮月本场生效的路径，按召唤、连击、治疗、反击排序。
    pub imbibitor_paths: Vec<ImbibitorLunaePath>,
    /// 双龙生效时的饮月实例和后台召唤实例，按此顺序配对。
    pub twin_dragons: Option<(crate::UnitId, crate::UnitId)>,
    /// 本场生效的史瓦罗改装编号，保留实际选取顺序和重复升级。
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
    pub(super) fn assemble_roster<M>(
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
        let upgrades = run.traits.svarog_progress();
        Ok(BattleRoster {
            moon_game,
            trait_equipment,
            members: finish(members, garden.as_ref()),
            aha_slots: run.traits.aha_slots().to_vec(),
            garden,
            train,
            base_summon_power: crate::generated_run_catalog::summon_power(run.s2_tier(200602)),
            counter_king,
            energy: crate::generated_run_catalog::energy_rules(run.s2_tier(200902)),
            combo_tiles,
            dissolution: run.effects.modifiers().dissolution,
            npcs: run.board.npcs().to_vec(),
            traits,
            dance_partners: run.active_trait_units(crate::traits::DANCE),
            ranger: run
                .active_trait_units(crate::traits::RANGER)
                .map(|[target]| target),
            phainon_flame: run.traits.phainon_flame(),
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
    moon_game: Option<crate::traits::MoonGame>,
    trait_equipment: Option<crate::items::TraitEquipment>,
    garden: Option<BattleGarden>,
    counter_king: Option<CounterKing>,
    combo_tiles: Option<crate::traits::ComboTiles>,
}
impl RunState {
    pub(crate) fn combat_stars(&self, temporary: &[BattlePromotion], id: crate::UnitId) -> u8 {
        temporary
            .iter()
            .find(|p| p.unit == id)
            .map_or_else(|| self.unit(id).stars, |p| p.stars)
    }
    /// 备战时可读的装备效果来源。复制不生成库存实例，卸装后立即消失。
    pub fn battle_equipment(&self, recipient: crate::UnitId) -> Vec<crate::items::Equipment> {
        self.battle_equipment_with(recipient, &[])
    }

    pub(crate) fn battle_equipment_with(
        &self,
        recipient: crate::UnitId,
        temporary: &[crate::items::Equipment],
    ) -> Vec<crate::items::Equipment> {
        self.battle_loadout(recipient, temporary).0
    }
    fn battle_loadout(
        &self,
        recipient: crate::UnitId,
        temporary: &[crate::items::Equipment],
    ) -> (
        Vec<crate::items::Equipment>,
        Option<crate::items::Equipment>,
    ) {
        let mut implant = None;
        let copied = self
            .twin_dragons()
            .and_then(|(moon, companion)| (moon == recipient).then_some(companion));
        let mut items: Vec<_> = self
            .items
            .equipment()
            .iter()
            .filter(|piece| !temporary.iter().any(|t| t.instance_id == piece.instance_id))
            .chain(temporary)
            .filter_map(|&item| {
                if item.location == (crate::items::EquipmentLocation::Implant { unit: recipient }) {
                    implant = Some(item);
                    return None;
                }
                let crate::items::EquipmentLocation::Equipped { unit, slot } = item.location else {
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
        self.items.append_dice_gear(&mut ordered, |unit| {
            self.recommendations(unit, self.board.back().contains(&Some(unit)))
        });
        self.items.apply_pam_privilege(implant, &mut ordered);
        (ordered, implant)
    }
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
        context: Option<(u64, crate::route::NodeKind)>,
    ) -> Result<Formation, BattleInputError> {
        let run = self;
        let mut train = run
            .traits
            .trailblaze_shop()
            .and_then(crate::traits::TrailblazeShop::train);
        let mut members = Vec::new();
        for (field, &occupant) in run.board.field().iter().enumerate() {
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
                let value = if field < run.board.front().len() {
                    &mut investment.front_power
                } else {
                    &mut investment.back_power
                };
                *value = value.saturating_add(power.into());
            }
            let light = active.and_then(|record| record.payload(run, id));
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
                let local = crate::traits::TraitId::from_index(index);
                let status = run.traits.status(local);
                LineupTrait {
                    id: run.catalog().trait_definition(local).s2_id,
                    members: status.members,
                    active_threshold: status.active_threshold,
                }
            })
            .collect();

        crate::traits::apply_trait_properties(&traits, &mut members);
        let combo_tiles = crate::traits::ComboTiles::for_lineup(run);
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
        let garden = run.traits.battle_garden(&members);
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
