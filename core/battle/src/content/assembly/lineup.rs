//! 从已有队员实例组装战斗。角色编号只用于查表，存档仍保存已装好的规则。
use super::*;
use crate::elements::{Element, ElementProfile};
use std::collections::BTreeMap;

/// 星魂加级前的账号等级，默认使用试用等级。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct SkillLevels {
    pub basic: u8,
    pub skill: u8,
    pub ultimate: u8,
    pub talent: u8,
    pub memosprite_skill: u8,
    pub memosprite_talent: u8,
    pub elation: u8,
}

impl Default for SkillLevels {
    fn default() -> Self {
        Self {
            basic: 5,
            skill: 8,
            ultimate: 8,
            talent: 8,
            memosprite_skill: 5,
            memosprite_talent: 5,
            elation: 10,
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Traces {
    pub b1: bool,
    pub b2: bool,
    pub b3: bool,
}

impl Default for Traces {
    fn default() -> Self {
        Self {
            b1: true,
            b2: true,
            b3: true,
        }
    }
}

/// 在具名手写场景中将角色养成绑定到已有队员。完整阵容由 UnitDefinition 自动生成绑定。
#[derive(Clone, Debug)]
pub struct CharacterBuild {
    /// 对应 Scenario.allies 中的实例 ID。
    pub owner: String,
    pub config: CharacterConfig,
    /// 优先于单位已有能量和玩法初始值，允许明确指定零。
    pub initial_energy: Option<f64>,
}

impl std::ops::Deref for CharacterBuild {
    type Target = CharacterConfig;
    fn deref(&self) -> &CharacterConfig {
        &self.config
    }
}
impl std::ops::DerefMut for CharacterBuild {
    fn deref_mut(&mut self) -> &mut CharacterConfig {
        &mut self.config
    }
}

/// 角色自身的养成和玩法参数。单位身份由装配时的阵容位置确定。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CharacterConfig {
    /// 基础角色或货币战争形态的编号。
    pub id: u32,
    pub stars: u8,
    pub eidolons: u8,
    /// 运营确定的本场实际穿戴装备编号，包含临时替换结果。
    pub equipment_ids: Vec<u32>,
    pub silver_wolf_console: Vec<u32>,
    /// 运营提供的个人 ExtraHeight，不含羁绊档位。
    pub extra_height: u32,
    /// 独立于常规星魂的额外星魂开关。
    pub ex_rank: bool,
    pub levels: SkillLevels,
    pub traces: Traces,
    pub technique: bool,
    /// 零沿用 technique，正数指定入战前使用秘技的次数。
    pub technique_uses: u8,
    pub break_damage: Option<BreakDamage>,
}

impl CharacterBuild {
    /// 按 4.8.0 GridFightEquipment 的 EquipType 统计普通槽位，重复编号逐件计入。
    /// 植入物使用独立槽位。352901 和 353005 虽在相邻编号段，仍占普通槽。
    pub(crate) fn normal_equipment_count(&self) -> usize {
        self.equipment_ids
            .iter()
            .filter(|&&id| {
                !matches!(id,
                    352301..=352304 | 352401..=352402 | 352404..=352406 |
                    352501..=352507 | 352601..=352608 | 352701..=352706 |
                    352801..=352804 | 353001..=353004 | 353101..=353106 |
                    353201..=353206 | 353301..=353304 | 353401..=353408 |
                    353501..=353508 | 353601
                )
            })
            .count()
    }

    /// 用本场普通装备件数替换模板值。未穿戴普通装备时清理旧键，保留队员的其他变量。
    fn sync_equipment_count(&self, mechanics: &mut Mechanics) {
        let counts = &mut mechanics.dynamic_values;
        let key = CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT;
        let count = self.normal_equipment_count();
        if count > 0 {
            counts
                .entry(self.owner.clone())
                .or_default()
                .insert(key.into(), count as f64);
        } else if let Some(values) = counts.get_mut(&self.owner) {
            if values.remove(key).is_some() && values.is_empty() {
                counts.remove(&self.owner);
            }
        }
    }

    pub fn new(owner: impl Into<String>, id: u32) -> Self {
        Self {
            owner: owner.into(),
            config: CharacterConfig::new(id),
            initial_energy: None,
        }
    }
}

impl CharacterConfig {
    /// 使用对应形态的试用技能等级创建角色养成。
    pub fn new(id: u32) -> Self {
        Self {
            id,
            stars: 1,
            eidolons: 0,
            equipment_ids: Vec::new(),
            silver_wolf_console: Vec::new(),
            extra_height: 0,
            ex_rank: false,
            levels: character_registration(id)
                .map(CharacterRegistration::trial_levels)
                .unwrap_or_default(),
            traces: Traces::default(),
            technique: false,
            technique_uses: 0,
            break_damage: None,
        }
    }
}

/// 按队员实例提供自动选人依据。最终输出权重与技能评分使用的标签分开传入。
#[derive(Clone, Copy, Debug, Default)]
pub struct AllyScore {
    pub carry_weight: f64,
    pub max_skill_tag_weight: f64,
    /// 角色 AI 的 DamageCarry 标签值，供翡翠等角色选择队友。
    pub damage_carry: f64,
    /// 角色 AI 的 DamageNeedAttack 标签，缺省值由具体选人规则提供。
    pub damage_need_attack: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct TeamBuild {
    /// 账号世界等级。遐蝶在五级及以上按八十级计算新蕊上限，缺省时按在场最高等级推算。
    pub world_level: Option<u8>,
    /// 账号是否持有遐蝶。持有时所有玩法均启用月茧，无需遐蝶参战。
    /// 缺省时仅从参战的基础形态（1407）推断持有。显式填 false 仍可通过试用启用。
    pub castorice_global_ready: Option<bool>,
    /// 本局是否试用遐蝶。试用须有遐蝶实际参战，货币战争前台和后台均可。
    pub castorice_trial: bool,
    /// 以攻击触发本场战斗的队员实例。缺省时按角色的无开战者规则选人。
    pub initiator: Option<String>,
    /// 本关基础攻击力，供按关卡基础量结算的效果使用。
    pub level_base_attack: f64,
    /// 输入备战永久薪火。角色安装时已加上本场临时薪火。
    pub phainon_flame: u32,
    /// S2 飞霄入战前的累计战勋。战后从本人 `feixiao/merit` 读取含初值的总数。
    pub feixiao_merit: u32,
    /// S2 赛飞儿入战前累计的翻飞之币充能，战后从本人 `cipher/coins` 读取含初值的总数。
    pub cipher_coins: u32,
    /// 运营层按本场生效的 511 专属奇美拉提供的基础充能。仅参与记账倍率计算，跨战累计另存。
    pub cipher_bonus_coins: u32,
    /// S2 海瑟音入战前的累计终结技次数。战后从本人 `hysilens.ultimates` 读取含初值的总数。
    pub hysilens_ultimates: u32,
    /// 运营层确认本场生效的海瑟音专属奇美拉 503 星级。未生效时为 0，生效时为 1 至 3。
    pub hysilens_chimera_stars: u8,
    /// 按当前运营目录的羁绊下标排列，含未激活的条目。
    /// 空列表表示本场没有羁绊记录，组装时清空场景模板中的旧记录。
    pub trait_status: Vec<LineupTrait>,
    /// 以队员实例 ID 为键，记录运营确认的本场羁绊编号，含追加和未激活的羁绊。
    /// 直接组装时，未提供编号的队员仅享受无羁绊要求的增伤。
    pub member_traits: BTreeMap<String, Vec<u32>>,
    /// 开场升星后、转化前开拓银轨成员的总星级，含运营追加的羁绊。
    pub trailblaze_stars: Option<u32>,
    pub imbibitor_lunae: Vec<ImbibitorLunaePath>,
    pub twin_dragons: Option<TwinDragonsBuild>,
    pub svarog: SvarogBuild,
    pub moment: Option<AhaMoment>,
    /// 按队员实例 ID 提供评分。后台翡翠在开战和重签时从当前前台选人。
    pub scores: BTreeMap<String, AllyScore>,
}

pub(crate) struct Team {
    base_ids: BTreeMap<String, u32>,
    /// 角色安装前，羁绊已交给 trait_status()，时刻由 register_performer 和星神共用。
    pub input: TeamBuild,
    pub elements: BTreeMap<String, Element>,
    /// 完成转化并确认参战后的角色星级与基础击破面板。
    pub stars: BTreeMap<String, u8>,
    pub break_profiles: BTreeMap<String, BreakDamage>,
    pub paths: BTreeMap<String, CharacterPath>,
    /// 入场转化后按留场队员统计，保留同编号装备的实际件数。
    pub equipment_ids: Vec<u32>,
    pub equipment_counts: BTreeMap<String, usize>,
}

impl Team {
    pub(crate) fn base_ids(&self) -> &BTreeMap<String, u32> {
        &self.base_ids
    }
}

enum Lineup<'a> {
    Characters(&'a [CharacterBuild]),
    Units(&'a [UnitDefinition], UnitCatalog<'a>),
    Fixed(&'a [(usize, UnitDefinition)], UnitCatalog<'a>),
}

enum LineupMode {
    Complete,
    WithFixedAllies,
}

impl Scenario {
    /// 全队增益落定后，仅为本次角色安装新增的忆灵复制一次主人面板。
    fn finish_memosprite_panels(&mut self, first: usize) {
        let m = &mut self.mechanics;
        for sprite in &mut m.memosprites[first..] {
            let Some((_, source)) = self
                .allies
                .iter()
                .zip(&m.currency_wars)
                .find(|(unit, _)| unit.id == sprite.owner)
            else {
                continue;
            };
            sprite.inherit_panel(source);
        }
    }

    /// 每位队员提供一份配置，按 allies 的顺序一次安装全队规则。
    /// 安装成功后锁定阵容，失败时保留原场景，可更正输入后重试。
    /// 直接组装时由调用方传入原阵容羁绊。整队共享一次时刻输入。
    pub fn install_lineup(
        &mut self,
        lineup: &[CharacterBuild],
        input: TeamBuild,
    ) -> Result<(), String> {
        self.install_lineup_with_items(
            lineup,
            input,
            |_| std::iter::empty::<()>(),
            |_, _, _| Ok(()),
        )
    }

    /// 未列入 lineup 的队友沿用手写配置，随全队一起锁定。
    /// 白厄转化的前台队友仍需提供编号和星级。
    pub fn install_lineup_with_fixed_allies(
        &mut self,
        lineup: &[CharacterBuild],
        input: TeamBuild,
    ) -> Result<(), String> {
        self.assemble_lineup(
            Lineup::Characters(lineup),
            input,
            LineupMode::WithFixedAllies,
            |_| std::iter::empty::<()>(),
            |_, _, _| Ok(()),
        )
    }

    /// 一次组装完整阵容。入场转化后、安装角色前，为每位留场者应用装备。
    /// 回调依次接收场景、战斗下标和原阵容下标。
    /// 回调可调整面板和装备效果，须保留阵容身份、站位、参与资格、星魂、羁绊和普通装备件数。
    pub fn install_lineup_with_equipment(
        &mut self,
        lineup: &[CharacterBuild],
        input: TeamBuild,
        equip: impl FnMut(&mut Self, usize, usize) -> Result<(), String>,
    ) -> Result<(), String> {
        self.install_lineup_with_items(lineup, input, std::iter::once, equip)
    }

    /// 按留场顺序从原阵容下标取出实际受益的装备，逐件应用到战斗下标。
    /// 每次回调后立即核对阵容，失败时跳过后续装备并回滚整个场景。
    pub fn install_lineup_with_items<I: IntoIterator>(
        &mut self,
        lineup: &[CharacterBuild],
        input: TeamBuild,
        items: impl FnMut(usize) -> I,
        equip: impl FnMut(&mut Self, usize, I::Item) -> Result<(), String>,
    ) -> Result<(), String> {
        self.assemble_lineup(
            Lineup::Characters(lineup),
            input,
            LineupMode::Complete,
            items,
            equip,
        )
    }

    /// 在空友方阵容中按输入顺序创建单位，安装全队角色、光锥和遗器套装。
    pub fn install_units(
        &mut self,
        units: &[UnitDefinition],
        input: TeamBuild,
        catalog: UnitCatalog<'_>,
    ) -> Result<(), String> {
        self.install_units_with_items(
            units,
            input,
            catalog,
            |_| std::iter::empty::<()>(),
            |_, _, _| Ok(()),
        )
    }

    /// 按转化前的场景下标为指定队员安装定义。其余队友沿用手写规则。
    pub fn install_units_with_fixed_allies(
        &mut self,
        units: &[(usize, UnitDefinition)],
        input: TeamBuild,
        catalog: UnitCatalog<'_>,
    ) -> Result<(), String> {
        self.assemble_lineup(
            Lineup::Fixed(units, catalog),
            input,
            LineupMode::WithFixedAllies,
            |_| std::iter::empty::<()>(),
            |_, _, _| Ok(()),
        )
    }

    /// 运营装备按原阵容下标取出，在安装角色和养成被动前应用到留场单位。
    pub fn install_units_with_items<I: IntoIterator>(
        &mut self,
        units: &[UnitDefinition],
        input: TeamBuild,
        catalog: UnitCatalog<'_>,
        items: impl FnMut(usize) -> I,
        equip: impl FnMut(&mut Self, usize, I::Item) -> Result<(), String>,
    ) -> Result<(), String> {
        self.assemble_lineup(
            Lineup::Units(units, catalog),
            input,
            LineupMode::Complete,
            items,
            equip,
        )
    }

    fn require_unassembled(&self) -> Result<(), String> {
        if self.mechanics.characters.lineup_installed || !self.mechanics.roster_only.is_empty() {
            return Err("lineup already installed".into());
        }
        Ok(())
    }

    /// 在运营组装的原星级面板上结算苏乐达畅饮。场格、队员和配置按相同顺序传入。
    pub fn apply_soulglad(
        &mut self,
        lineup: &mut [CharacterBuild],
        seed: u64,
    ) -> Result<(), String> {
        self.require_unassembled()?;
        if self.mechanics.characters.soulglad_applied {
            return Err("Soulglad promotion already applied".into());
        }
        self.apply_soulglad_promotion(lineup, seed)
    }

    /// 在场景副本上按本次整队输入覆盖羁绊，再执行转化、装备和角色安装。
    /// 完整阵容与保留手写队友的阵容共用这一流程，失败时保留原场景。
    fn assemble_lineup<I: IntoIterator>(
        &mut self,
        lineup: Lineup<'_>,
        input: TeamBuild,
        mode: LineupMode,
        mut items: impl FnMut(usize) -> I,
        mut equip: impl FnMut(&mut Self, usize, I::Item) -> Result<(), String>,
    ) -> Result<(), String> {
        self.require_unassembled()?;
        let mut draft = self.clone();
        let scene = &mut draft;
        use std::borrow::Cow;
        let (mut lineup, units, catalog) = match lineup {
            Lineup::Characters(c) => (Cow::Borrowed(c), Vec::new(), UnitCatalog::default()),
            Lineup::Units(units, catalog) => {
                if !scene.allies.is_empty() || units.is_empty() {
                    return Err("expected non-empty definitions and an empty ally roster".into());
                }
                let mut builds = Vec::with_capacity(units.len());
                for (i, def) in units.iter().enumerate() {
                    let unit = def.create_unit(i);
                    builds.push(def.bind(&unit));
                    scene.allies.push(unit);
                }
                (Cow::Owned(builds), units.iter().collect(), catalog)
            }
            Lineup::Fixed(entries, catalog) => {
                let mut builds = Vec::with_capacity(entries.len());
                for (i, def) in entries {
                    let unit = scene
                        .allies
                        .get_mut(*i)
                        .ok_or_else(|| format!("unknown ally slot {i}"))?;
                    unit.stats = def.stats.clone();
                    unit.initial_hp = def.initial_hp;
                    unit.initial_energy = 0.;
                    builds.push(def.bind(unit));
                }
                (
                    Cow::Owned(builds),
                    entries.iter().map(|(_, u)| u).collect(),
                    catalog,
                )
            }
        };
        scene.validate_opposing_ids()?;
        if lineup.iter().any(|b| b.technique_uses > 0 && !b.technique) {
            for b in lineup.to_mut() {
                b.technique |= b.technique_uses > 0;
            }
        }
        let lineup = lineup.as_ref();
        let mut slots = vec![None; scene.allies.len()];
        let mut team = Team {
            base_ids: BTreeMap::new(),
            input,
            elements: BTreeMap::new(),
            stars: BTreeMap::new(),
            break_profiles: BTreeMap::new(),
            paths: BTreeMap::new(),
            equipment_ids: Vec::new(),
            equipment_counts: BTreeMap::new(),
        };
        if !team.input.level_base_attack.is_finite() || team.input.level_base_attack < 0. {
            return Err("invalid level base attack".into());
        }
        let mut indices = BTreeMap::new();
        for (i, unit) in scene.roster() {
            if unit.id.trim().is_empty() || indices.insert(unit.id.as_str(), i).is_some() {
                return Err(format!("expected unique lineup owner {:?}", unit.id));
            }
        }
        for (id, score) in &team.input.scores {
            if !indices.contains_key(id.as_str())
                || !score.carry_weight.is_finite()
                || !score.max_skill_tag_weight.is_finite()
                || !score.damage_carry.is_finite()
                || score
                    .damage_need_attack
                    .is_some_and(|x| !x.is_finite() || x < 0.)
            {
                return Err(format!("invalid ally score for {id:?}"));
            }
        }
        let mut retained: Vec<_> = (0..slots.len()).map(|i| (i, None)).collect();
        for (n, build) in lineup.iter().enumerate() {
            let &i = indices
                .get(build.owner.as_str())
                .ok_or_else(|| format!("unknown lineup owner {:?}", build.owner))?;
            if slots[i].replace(build).is_some() {
                return Err(format!("duplicate lineup owner {:?}", build.owner));
            }
            build.validate()?;
            if let Some(&unit) = units.get(n) {
                catalog.validate(unit)?;
                retained[i].1 = Some(unit);
            }
        }
        if let LineupMode::Complete = mode {
            if let Some(i) = slots.iter().position(Option::is_none) {
                return Err(format!("missing lineup build for {:?}", scene.allies[i].id));
            }
        }

        let m = &mut scene.mechanics;
        m.characters.lineup_installed = true;
        m.trait_status = std::mem::take(&mut team.input.trait_status);
        // 显式场格优先。缺少场格和面板的独立战斗沿用注册表默认排。
        if m.currency_wars.is_empty()
            && lineup.iter().any(|b| {
                character_registration(b.id).is_some_and(|r| r.form != CharacterForm::Base)
            })
        {
            m.currency_wars = slots
                .iter()
                .enumerate()
                .map(|(i, &build)| m.lineup_panel(i, build))
                .collect();
        }
        for (i, entry) in slots.iter().enumerate() {
            let Some(build) = entry else { continue };
            let row = m
                .line_row(i)
                .ok_or_else(|| format!("incompatible position for {:?}", build.owner))?;
            if build.technique_uses > 1
                && character_registration(build.id).and_then(|reg| reg.repeated_technique_row)
                    != Some(row)
            {
                return Err(format!(
                    "repeated technique unsupported for {:?}",
                    build.owner
                ));
            }
            if row == BattleRow::Front && currency_wars_rules::requires_back_row(build.id) {
                return Err(format!("back row required for {:?}", build.owner));
            }
            if let Some(panel) = m.currency_wars.get_mut(i) {
                panel.row = row;
                panel.eidolons = build.eidolons;
            }
        }
        let converted = scene.convert_front_allies(&slots, &mut team.input)?;
        for i in converted.into_iter().rev() {
            scene.allies.remove(i);
            slots.remove(i);
            retained.remove(i);
        }
        let mut registered = Vec::new();
        for (i, entry) in slots.iter().enumerate() {
            if let Some(build) = *entry {
                let reg = character_registration(build.id)
                    .ok_or_else(|| format!("unsupported character {}", build.id))?;
                let reg = match (reg.form, scene.mechanics.ally_row(i)) {
                    (
                        CharacterForm::FrontReplacement | CharacterForm::FrontTalent,
                        BattleRow::Back,
                    ) => {
                        let actions = &mut scene.allies[i].actions;
                        if !actions.is_empty() && !waiting(actions) {
                            return Err(format!(
                                "already configured actions for {:?}",
                                build.owner
                            ));
                        }
                        actions.clear();
                        scene.mechanics.roster_only.insert(i);
                        team.input.scores.remove(&build.owner);
                        if let Some(moment) = &mut team.input.moment {
                            moment.elation.remove(&build.owner);
                            moment.performers.retain(|p| p.owner != build.owner);
                        }
                        continue;
                    }
                    (CharacterForm::Back, BattleRow::Front) => character_registration(reg.base_id)
                        .ok_or_else(|| format!("missing base character {}", reg.base_id))?,
                    _ => reg,
                };
                team.elements.insert(build.owner.clone(), reg.element);
                team.stars.insert(build.owner.clone(), build.stars);
                if let Some(profile) = build.break_damage {
                    team.break_profiles.insert(build.owner.clone(), profile);
                }
                if let Some(path) = reg.path {
                    team.paths.insert(build.owner.clone(), path);
                }
                team.equipment_ids.extend_from_slice(&build.equipment_ids);
                build.sync_equipment_count(&mut scene.mechanics);
                team.equipment_counts
                    .insert(build.owner.clone(), build.equipment_ids.len());
                registered.push((i, build, reg));
            }
        }
        let mut locked = None;
        for (index, &(original, _)) in retained.iter().enumerate() {
            if !scene.is_participant(index) {
                continue;
            }
            for item in items(original) {
                let guard = locked.get_or_insert_with(|| EquipmentLineup::capture(scene));
                equip(scene, index, item)?;
                guard.validate(scene)?;
            }
        }
        // 转化移除和装备回调都可能改变参与 ID 匹配的名单。
        scene.validate_opposing_ids()?;
        let m = &scene.mechanics;
        if !m.currency_wars.is_empty() && m.currency_wars.len() != slots.len() {
            return Err("currency wars panels must match allies".into());
        }
        for &(i, build, reg) in &registered {
            team.base_ids.insert(build.owner.clone(), reg.base_id);
            scene.prepare_character(i, build, reg)?;
            // 先汇总留场角色的容量，再按最终上限生成各档强化动作。
            let points = &mut scene.ally_skill_points;
            points.maximum = points
                .maximum
                .checked_add((reg.growth.skill_point_bonus)(build))
                .ok_or("skill point maximum overflow")?;
        }
        scene.mechanics.validate_positions(slots.len())?;
        let mut moment = team.input.moment.take();
        let mut after_install = setup::AfterInstall::default();
        let first_sprite = scene.mechanics.memosprites.len();
        for &(i, build, reg) in &registered {
            let mut setup = scene.character_setup(i, &mut moment, &mut after_install);
            (reg.install)(&mut setup, build, reg, &team)?;
        }
        let mut units: Vec<_> = scene.allies.iter().map(|u| (u.id.clone(), None)).collect();
        for (i, build, reg) in registered {
            units[i].1 =
                Some(catalog.install(scene, i, build, reg, retained[i].1, &mut after_install)?);
        }
        scene.mechanics.characters.units = units;
        let mut links = scene.team_link_setup(&team);
        for link in after_install.links.drain(..) {
            link(&mut links)?;
        }
        if let Some(pair) = &team.input.twin_dragons {
            links.bind_twin_dragons(lineup, pair, &team.input.imbibitor_lunae)?;
        }
        team.install_global_skills(scene, &slots)?;
        scene.install_team_moment(moment)?;
        after_install.finish_listeners(&mut scene.mechanics.triggers)?;
        scene.finish_memosprite_panels(first_sprite);
        *self = draft;
        Ok(())
    }
}

/// 首件装备生效前记录转化后的阵容。面板数值和其他变量仍可由装备调整。
struct EquipmentLineup {
    members: Vec<(String, Option<u64>)>,
    positions: Vec<BattlePosition>,
    panels: Vec<(BattleRow, u8)>,
    roster_only: std::collections::BTreeSet<usize>,
    traits: Vec<LineupTrait>,
}

impl EquipmentLineup {
    fn count(m: &Mechanics, owner: &str) -> Option<u64> {
        m.dynamic_values
            .get(owner)?
            .get(CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT)
            .map(|value| value.to_bits())
    }

    fn capture(scene: &Scenario) -> Self {
        let m = &scene.mechanics;
        Self {
            members: scene
                .allies
                .iter()
                .map(|unit| (unit.id.clone(), Self::count(m, &unit.id)))
                .collect(),
            positions: m.ally_positions.clone(),
            panels: m
                .currency_wars
                .iter()
                .map(|p| (p.row, p.eidolons))
                .collect(),
            roster_only: m.roster_only.clone(),
            traits: m.trait_status.clone(),
        }
    }

    fn validate(&self, scene: &Scenario) -> Result<(), String> {
        let m = &scene.mechanics;
        if !m.characters.lineup_installed
            || m.ally_positions != self.positions
            || m.roster_only != self.roster_only
            || m.trait_status != self.traits
            || m.currency_wars
                .iter()
                .map(|p| (p.row, p.eidolons))
                .ne(self.panels.iter().copied())
        {
            return Err("equipment changed lineup configuration".into());
        }
        if scene.allies.len() != self.members.len() {
            return Err("equipment changed lineup size".into());
        }
        for ((owner, count), unit) in self.members.iter().zip(&scene.allies) {
            if unit.id != *owner {
                return Err(format!("equipment changed lineup owner {owner:?}"));
            }
            if Self::count(m, owner) != *count {
                return Err(format!(
                    "equipment changed normal equipment count for {owner:?}"
                ));
            }
        }
        Ok(())
    }
}

impl Scenario {
    fn prepare_character(
        &mut self,
        i: usize,
        build: &CharacterBuild,
        reg: &CharacterRegistration,
    ) -> Result<(), String> {
        if reg.form == CharacterForm::Base && self.mechanics.line_row(i) != Some(reg.row) {
            return Err(format!("incompatible position for {:?}", build.owner));
        }
        let unit = &mut self.allies[i];
        if waiting(&unit.actions) {
            unit.actions.clear();
        } else if !unit.actions.is_empty() {
            return Err(format!("already configured actions for {:?}", unit.id));
        }
        unit.max_energy = reg.max_energy;
        unit.initial_energy = build
            .initial_energy
            .unwrap_or(if unit.initial_energy == 0. {
                reg.initial_energy
            } else {
                unit.initial_energy
            });
        if !(0.0..=unit.max_energy).contains(&unit.initial_energy) {
            return Err(format!("invalid initial energy for {:?}", unit.id));
        }
        self.mechanics
            .prepare_element(&unit.id, &self.waves, reg.element);
        Ok(())
    }
}

impl Mechanics {
    /// 升星、选择形态和创建面板共用阵位。固定队友缺少配置时沿用手写场景默认排。
    pub(super) fn lineup_row(
        &self,
        index: usize,
        build: Option<&CharacterBuild>,
    ) -> Option<BattleRow> {
        let row = self.line_row(index)?;
        if self.ally_positions.is_empty() && self.currency_wars.is_empty() {
            if let Some(reg) = build.and_then(|b| character_registration(b.id)) {
                return Some(reg.row);
            }
        }
        Some(row)
    }

    pub(super) fn lineup_panel(
        &self,
        index: usize,
        build: Option<&CharacterBuild>,
    ) -> CurrencyWarsPanel {
        CurrencyWarsPanel {
            row: self.lineup_row(index, build).unwrap_or(BattleRow::Front),
            eidolons: build.map_or(0, |b| b.eidolons),
            ..Default::default()
        }
    }

    pub(super) fn prepare_element(&mut self, owner: &str, waves: &[Vec<Unit>], element: Element) {
        let blank = || ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        };
        let profiles = &mut self.element_profiles;
        profiles
            .entry(owner.into())
            .or_insert_with(blank)
            .damage_bonus
            .entry(element)
            .or_insert(0.);
        // 先比较缺省值再写面板，避免把第一个实例的抗性当成显式共享配置。
        let mut defaults = BTreeMap::new();
        for foe in waves.iter().flatten() {
            if profiles
                .get(&foe.id)
                .is_some_and(|profile| profile.resistance.contains_key(&element))
            {
                continue;
            }
            let value = Some(foe.stats.resistance);
            let shared = defaults.entry(foe.id.as_str()).or_insert(value);
            if *shared != value {
                *shared = None;
            }
        }
        for (id, shared) in defaults {
            let profile = profiles.entry(id.into()).or_insert_with(blank);
            if let Some(resistance) = shared {
                profile.resistance.insert(element, resistance);
            } else {
                self.instance_resistance_elements
                    .entry(id.into())
                    .or_default()
                    .insert(element);
            }
        }
    }
}

pub(crate) fn waiting(actions: &[Action]) -> bool {
    matches!(actions, [a] if a.id == "wait" && a.kind == ActionKind::Basic
        && a.sp_cost == 0 && a.sp_gain == 0 && a.energy_cost == 0. && a.energy_gain == 0.
        && (a.effects.is_empty() || matches!(a.effects.as_slice(),
            [Effect::Energy { amount: 0., target: Target::SelfUnit }])))
}

impl CharacterBuild {
    fn validate(&self) -> Result<(), String> {
        let l = self.levels;
        // 前台转化可能消耗尚未实现技能的队员，仍须校验其养成。
        let growth = character_registration(self.id).map_or(registry::STANDARD, |r| r.growth);
        let max_stars = growth
            .max_stars
            .unwrap_or_else(|| crate::content::currency_wars::soulglad::max_stars(self.id));
        if !self.silver_wolf_console.is_empty() {
            let validate = growth
                .console
                .ok_or_else(|| format!("invalid console for {:?}", self.owner))?;
            validate(self)?;
        }
        if !(1..=max_stars).contains(&self.stars)
            || self.eidolons > 6
            || [l.basic, l.memosprite_skill, l.memosprite_talent]
                .iter()
                .any(|v| !(1..=6).contains(v))
            || [l.skill, l.ultimate, l.talent, l.elation]
                .iter()
                .any(|v| !(1..=10).contains(v))
        {
            return Err(format!(
                "invalid stars, eidolons or levels for {:?}",
                self.owner
            ));
        }
        if let Some(b) = self.break_damage {
            b.validate_panel()?;
        }
        Ok(())
    }
}

impl BreakDamage {
    pub(crate) fn validate_panel(self) -> Result<(), String> {
        if !self.level_multiplier.is_finite()
            || self.level_multiplier <= 0.
            || !self.stance_unit.is_finite()
            || self.stance_unit <= 0.
            || !self.break_effect.is_finite()
            || self.break_effect < 0.
        {
            return Err("invalid character break damage".into());
        }
        Ok(())
    }
}
