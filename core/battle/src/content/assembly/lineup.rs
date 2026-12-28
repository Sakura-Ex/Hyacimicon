//! 把角色养成和队伍输入安装到战斗场景。
//!
//! 空阵容用 [`crate::model::Scenario::install_units`] 创建队员，已有手写队员用
//! [`crate::model::Scenario::install_lineup`] 绑定 [`CharacterBuild`]。
//! 两条路径都接收一份 [`TeamBuild`]。成功后场景保存已装好的规则并锁定阵容，
//! 失败时丢弃场景副本，可更正输入后重试。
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
    /// 普攻等级，1 至 6，默认 5。
    pub basic: u8,
    /// 战技等级，1 至 10，默认 8。
    pub skill: u8,
    /// 终结技等级，1 至 10，默认 8。
    pub ultimate: u8,
    /// 天赋等级，1 至 10，默认 8。
    pub talent: u8,
    /// 忆灵技等级，1 至 6，默认 5。
    pub memosprite_skill: u8,
    /// 忆灵天赋等级，1 至 6，默认 5。
    pub memosprite_talent: u8,
    /// 欢愉技等级，1 至 10，默认 10。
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
/// 角色三项额外能力的解锁状态，默认全部解锁。
pub struct Traces {
    /// 第一项额外能力是否解锁。
    pub b1: bool,
    /// 第二项额外能力是否解锁。
    pub b2: bool,
    /// 第三项额外能力是否解锁。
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

/// 将角色养成绑定到手写场景中队员。
///
/// 按实例 ID 匹配，同一角色的多个实例须分别绑定。使用 [`crate::content::UnitDefinition`]
/// 创建队员时，装配方自动生成绑定。
///
/// # 示例
///
/// 为已有队员指定星魂和零入场能量。
///
/// ```
/// use battle_core::content::CharacterBuild;
///
/// let mut build = CharacterBuild::new(battle_core::model::UnitId(0), 1107);
/// assert_eq!(build.initial_energy, None);
/// build.eidolons = 2;
/// build.initial_energy = Some(0.);
/// assert_eq!(build.config.eidolons, 2);
/// assert_eq!(build.owner, battle_core::model::UnitId(0));
/// ```
#[derive(Clone, Debug)]
pub struct CharacterBuild {
    /// 场景中的友方实例 ID，安装回调沿用该 ID。
    pub owner: UnitId,
    /// 该实例的养成，可通过绑定直接读写其字段。
    pub config: CharacterConfig,
    /// 显式值须在零与实际能量上限之间，含两端。缺省时优先沿用单位已有的非零能量，再用形态入场值。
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
    /// 本场星级，从 1 开始，上限由对应形态的成长规则决定。
    pub stars: u8,
    /// 常规星魂数，0 至 6。
    pub eidolons: u8,
    /// 运营确定的本场实际穿戴装备编号，包含临时替换结果。重复编号逐件计数，植入物另占槽位。
    /// 装配时据此同步普通装备件数，具体装备效果由调用方通过装备回调安装。
    pub equipment_ids: Vec<u32>,
    /// 银狼的控制台选项，按星级从低到高排列。仅支持控制台的形态可传非空列表。
    pub silver_wolf_console: Vec<u32>,
    /// 运营提供的个人 ExtraHeight，不含羁绊档位。
    pub extra_height: u32,
    /// 独立于常规星魂的额外星魂开关。
    pub ex_rank: bool,
    /// 星魂加级前的技能等级，装配时逐项检查，包括未使用的技能。
    pub levels: SkillLevels,
    /// 角色的额外能力开关。
    pub traces: Traces,
    /// 是否使用入战秘技。显式次数为正时装配方会开启此项。
    pub technique: bool,
    /// 零沿用 `technique`，正数指定入战前使用秘技的次数。超过一次时须由该形态和站位支持。
    pub technique_uses: u8,
    /// 可选基础击破面板。等级倍率和韧性单位须为正，击破特攻可为零，三者均须有限。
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
                .entry(self.owner)
                .or_default()
                .insert(key.into(), count as f64);
        } else if let Some(values) = counts.get_mut(&self.owner) {
            if values.remove(&key.into()).is_some() && values.is_empty() {
                counts.remove(&self.owner);
            }
        }
    }

    /// 将已有实例 ID 与角色编号配对，使用 [`CharacterConfig::new`] 的默认养成，保留能量缺省值。
    pub fn new(owner: UnitId, id: u32) -> Self {
        Self {
            owner,
            config: CharacterConfig::new(id),
            initial_energy: None,
        }
    }
}

impl CharacterConfig {
    /// 创建一星、零星魂、额外能力全开且未使用秘技的角色养成。
    /// 优先使用对应形态的试用技能等级。查不到编号时使用 [`SkillLevels`] 默认值，留场参战时须有角色注册记录。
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
    /// 最终输出权重，须为有限值。
    pub carry_weight: f64,
    /// 技能标签的最高权重，须为有限值。
    pub max_skill_tag_weight: f64,
    /// 角色 AI 的 DamageCarry 标签值，须为有限值，供翡翠等角色选择队友。
    pub damage_carry: f64,
    /// 角色 AI 的 DamageNeedAttack 标签，指定时须有限且非负，缺省值由具体选人规则提供。
    pub damage_need_attack: Option<f64>,
    /// DamageNeedNoCrit，取 0 至 1。花火按其补数计算暴击收益权重。
    pub damage_need_no_crit: Option<f64>,
}

/// 运营层为绯英选定的幻月游戏进度。每场按一种规则计算终结技倍率。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoonGame {
    /// 缺省值，或唱名游戏中绯英未持有主角光环。
    #[default]
    Inactive,
    /// 愿力游戏中已完成的愿力升级次数。
    Wishes(u32),
    /// 经验游戏中当前的商店等级。
    Shop(u8),
    /// 唱名游戏中绯英持有主角光环。
    Protagonist,
}

/// 所有队员引用均使用场景中的友方 ID。
#[derive(Clone, Debug, Default)]
/// 运营层为本次整队装配提供的共享参数。
///
/// 自动创建队员时，按阵容位置
/// 生成实例 ID。装配会消费这份输入，重试时可重新构造或预先克隆。
pub struct TeamBuild {
    /// 账号世界等级。遐蝶在五级及以上按八十级计算新蕊上限，缺省时按在场最高等级推算。
    pub world_level: Option<u8>,
    /// 账号是否持有遐蝶。持有时所有玩法均启用月茧，无需遐蝶参战。
    /// 缺省时仅从参战的基础形态（1407）推断持有。显式填 false 仍可通过试用启用。
    pub castorice_global_ready: Option<bool>,
    /// 本局是否试用遐蝶。试用须有遐蝶实际参战，货币战争前台和后台均可。
    pub castorice_trial: bool,
    /// 以攻击触发本场战斗的队员实例。缺省时按角色的无开战者规则选人。
    pub initiator: Option<UnitId>,
    /// 本关基础攻击力，须有限且非负，默认零，供按关卡基础量结算的效果使用。
    pub level_base_attack: f64,
    /// 输入备战永久薪火。角色安装时已加上本场临时薪火。
    pub phainon_flame: u32,
    /// S2 飞霄入战前的累计战勋。战后从本人 `feixiao/merit` 读取含初值的总数。
    pub feixiao_merit: u32,
    /// 入战前保留的优势口袋层数。本体上限 3，S2 上限 99。胜利后用本人 `boothill/pocket` 的结算值覆盖。
    pub boothill_pocket: u8,
    /// S2 巡猎三月七从此前战斗累计获得的后台强度，首场填零。
    pub march_7th_hunt_growth: f64,
    /// S2 后台巡猎三月七开场拜师的前台队员实例。
    pub march_7th_hunt_master: Option<UnitId>,
    /// 秘技开场战技的军功接收者。指定时须为参战的前台角色，省略时选首位前台。
    pub cerydra_target: Option<UnitId>,
    /// S2 赛飞儿入战前累计的翻飞之币充能，战后从本人 `cipher/coins` 读取含初值的总数。
    pub cipher_coins: u32,
    /// 运营层按本场生效的 511 专属奇美拉提供的基础充能。仅参与记账倍率计算，跨战累计另存。
    pub cipher_bonus_coins: u32,
    /// S2 海瑟音入战前的累计终结技次数。战后从本人 `hysilens.ultimates` 读取含初值的总数。
    pub hysilens_ultimates: u32,
    /// 运营层确认本场生效的海瑟音专属奇美拉 503 星级。未生效时为 0，生效时为 1 至 3。
    pub hysilens_chimera_stars: u8,
    /// 运营层确认生效的 504 号奇美拉星级。0 表示未启用，生效时填 1 至 3。
    pub evernight_chimera_stars: u8,
    /// 那刻夏入战前的魔术技巧总层数。下一场使用结算值 `anaxa.magic_layers`，单次未配对的战技留在本场。
    pub anaxa_magic_layers: u32,
    /// 运营层确认生效的 510 号奇美拉星级。0 表示未启用，生效时填 1 至 3。
    pub anaxa_chimera_stars: u8,
    /// 绯英本场的幻月游戏规则与进度。
    pub moon_game: MoonGame,
    /// 绯英此前累计的增伤层数。战后从本人 `evanescia/amplification` 读取含初值的总层数。
    pub evanescia_layers: u32,
    /// 按当前运营目录的羁绊下标排列，含未激活的条目。
    /// 空列表表示本场没有羁绊记录，组装时清空场景模板中的旧记录。
    pub trait_status: Vec<LineupTrait>,
    /// 以队员实例 ID 为键，记录运营确认的本场羁绊编号，含追加和未激活的羁绊。
    /// 直接组装时，未提供编号的队员仅享受无羁绊要求的增伤。
    pub member_traits: BTreeMap<UnitId, Vec<u32>>,
    /// 开场升星后、开拓银轨成员的总星级，含运营追加的羁绊。
    pub trailblaze_stars: Option<u32>,
    /// 本场已选的饮月分支，供角色和双龙吟联动读取。
    pub imbibitor_lunae: Vec<ImbibitorLunaePath>,
    /// 运营确认激活的双龙吟配对，装完角色和养成被动后绑定。
    pub twin_dragons: Option<TwinDragonsBuild>,
    /// 货币战争克拉拉使用的史瓦罗配置。
    pub svarog: SvarogBuild,
    /// 整队共用的时刻配置，角色登记参演信息后统一安装。
    pub moment: Option<AhaMoment>,
    /// 按队员实例 ID 提供评分。后台翡翠在开战和重签时从当前前台选人。
    pub scores: BTreeMap<UnitId, AllyScore>,
}

pub(crate) struct Team {
    base_ids: BTreeMap<UnitId, u32>,
    /// 参战队员的本场形态编号。仅供组装时核对个人增益条件。
    pub form_ids: BTreeMap<UnitId, u32>,
    ranks: Vec<(u32, u8)>,
    /// 角色安装前，羁绊已交给 trait_status()，时刻由 register_performer 和星神共用。
    pub input: TeamBuild,
    pub elements: BTreeMap<UnitId, Element>,
    /// 参战角色的赛季 DamageCarry 覆盖值。缺省时保留未知。
    pub damage_carry: BTreeMap<UnitId, Option<f64>>,
    /// 参战角色星级与基础击破面板。
    pub stars: BTreeMap<UnitId, u8>,
    pub break_profiles: BTreeMap<UnitId, BreakDamage>,
    pub paths: BTreeMap<UnitId, CharacterPath>,
    /// 已参战队员入场前各自使用的秘技次数。
    pub technique_counts: BTreeMap<UnitId, u8>,
    /// 按参战队员统计，保留同编号装备的实际件数。
    pub equipment_ids: Vec<u32>,
    pub equipment_counts: BTreeMap<UnitId, usize>,
}

impl Team {
    /// 按参战实例读取输出标签。显式评分（含零）优先，缺省时取该队员的赛季值。
    pub(crate) fn damage_carry_for(&self, id: UnitId) -> Option<f64> {
        self.input
            .scores
            .get(&id)
            .map(|score| score.damage_carry)
            .or_else(|| self.damage_carry.get(&id).copied().flatten())
    }

    /// PowerOfDamageCarry 为 2 的抽选。先用完整抽样权重，其次用同一来源的标签。
    pub(crate) fn carry_weights(&self, eligible: impl Fn(UnitId) -> bool) -> BTreeMap<UnitId, f64> {
        let scores = &self.input.scores;
        if scores
            .iter()
            .any(|(&id, s)| eligible(id) && s.carry_weight > 0.)
        {
            return scores
                .iter()
                .filter(|(id, _)| eligible(**id))
                .map(|(&id, s)| (id, s.carry_weight.max(0.)))
                .collect();
        }
        let supplied = scores.keys().any(|&id| eligible(id));
        let tags = self
            .damage_carry
            .iter()
            .filter(|(id, _)| eligible(**id))
            .map(|(&id, &value)| {
                (
                    id,
                    if supplied {
                        scores.get(&id).map(|s| s.damage_carry)
                    } else {
                        value
                    },
                )
            });
        let Some(max) = tags
            .clone()
            .try_fold(0.0_f64, |max, (_, v)| Some(max.max(v?)))
        else {
            return Default::default();
        };
        if max <= 0. {
            return Default::default();
        }
        tags.filter_map(|(id, v)| Some((id, (v?.max(0.) / max).powi(2))))
            .collect()
    }

    /// 按本体编号检查留场角色是否达到指定星魂，适用于本体和玩法形态。
    pub(crate) fn has_eidolon(&self, base: u32, rank: u8) -> bool {
        self.ranks.iter().any(|&(id, n)| id == base && n >= rank)
    }
    pub(crate) fn base_ids(&self) -> &BTreeMap<UnitId, u32> {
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
            if let Some(source) = m.currency_wars.get(sprite.owner.index()) {
                sprite.inherit_panel(source);
            }
        }
    }

    /// 按 `owner` 匹配手写场景中的队员，按场景友方阵容顺序安装。
    /// 队员动作应为空或为占位等待动作。缺失、重复、未知的绑定或已有其他动作都会导致装配失败。
    /// 输入 ID 依次分配给友方、按波次排列的敌人、已有忆灵和按主人排序的已有变身。
    /// 角色新增的忆灵排在已有忆灵之后，所有变身再按主人排序。手写规则随实例重绑。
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
    /// 前台白厄按其他前台队员的编号和星级计算临时薪火，这些队员须提供养成配置。绑定按实例 ID 匹配，失败时保留原场景。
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

    /// 按场景中的友方顺序，在安装角色前为每位参战者调用一次装备回调。
    /// 回调接收场景副本和队员在 `allies` 中的下标。角色配置切片可按其他顺序提供。
    /// 回调可调整面板和装备效果，须保留阵容身份、站位、参与资格、星魂、羁绊和普通装备件数。
    pub fn install_lineup_with_equipment(
        &mut self,
        lineup: &[CharacterBuild],
        input: TeamBuild,
        mut equip: impl FnMut(&mut Self, usize) -> Result<(), String>,
    ) -> Result<(), String> {
        self.install_lineup_with_items(lineup, input, |_| [()], |scene, i, ()| equip(scene, i))
    }

    /// 按参战队员的阵容下标取出装备，逐件应用到同一位置。
    /// 每位参战者调用一次 `items`，按迭代顺序将场景副本、最终下标和单件装备传给 `equip`。
    /// 每件完成后检查 [`Self::install_lineup_with_equipment`] 的阵容约束。
    /// 失败时停止迭代并回滚场景，回调在场景外产生的副作用保留。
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
    ///
    /// 传入非空的 [`crate::content::UnitDefinition`] 切片。先校验养成和装备目录，再确定参战资格，
    /// 为参战者安装角色、光锥和套装，最后绑定队伍联动。成功后用 [`Self::unit_definition`] 查询。
    ///
    /// # 错误
    ///
    /// 阵容已锁定、已有友方、输入为空、配置无效或安装失败时，场景保持调用前的状态。
    /// 成功后如需更换阵容，请从装配前的场景副本开始。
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

    /// 按场景下标为指定队员安装定义。其余队友沿用手写规则。
    ///
    /// 保留原实例 ID，替换面板和初始生命，按定义或形态重新确定入场能量。
    /// 下标越界、重复指定队员或安装失败时保留原场景。成功后固定队友也随阵容一起锁定。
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

    /// 在 [`Self::install_units`] 的角色安装前逐件应用运营装备。
    ///
    /// 仅对参战者按阵容顺序调用 `items`，参数是输入下标。
    /// 按返回的迭代顺序调用 `equip`，传入场景副本、最终友方下标和装备。
    /// 每件都须保持 [`Self::install_lineup_with_equipment`] 的阵容约束。
    /// 失败时停止处理并回滚场景，闭包捕获的外部状态由调用方恢复。
    ///
    /// # 示例
    ///
    /// 运营装备改变场景面板，装配记录仍保留账号输入。
    ///
    /// ```
    /// use battle_core::content::{UnitCatalog, UnitDefinition, TeamBuild};
    /// # use battle_core::model::{Scenario, SkillPoints, Stats};
    /// # let stats = Stats {
    /// #     level: 80, max_hp: 3000., attack: 1500., defense: 900., speed: 100., taunt: 1.,
    /// #     crit_rate: 0., crit_damage: 0., damage_bonus: 0., defense_reduction: 0.,
    /// #     defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
    /// #     damage_reduction: 0., independent_multiplier: 1., toughness_broken: false,
    /// #     healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
    /// # };
    /// # let mut scene = Scenario {
    /// #     mechanics: Default::default(), max_av: 1000., max_actions: 100,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![], waves: vec![],
    /// # };
    /// let clara = UnitDefinition::new(1107, stats);
    /// let base = clara.stats.attack;
    /// let bonuses = [[10., 20.]];
    /// scene.install_units_with_items(
    ///     &[clara], TeamBuild::default(), UnitCatalog::default(),
    ///     |original| bonuses[original],
    ///     |draft, index, bonus| {
    ///         draft.allies[index].stats.attack += bonus;
    ///         Ok(())
    ///     },
    /// ).unwrap();
    /// assert_eq!(scene.allies[0].stats.attack, base + 30.);
    /// assert_eq!(scene.unit_definition(0).unwrap().stats.attack, base);
    /// ```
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

    /// 在安装阵容前用给定种子结算苏乐达畅饮。场格、队员和配置按相同顺序传入。
    ///
    /// 选中队员后同步提高传入配置的星级并更新场景生命、速度和玩法面板。后续安装应使用更新后的配置。
    /// 未选中时返回成功且保留原值。已升星、阵容已锁定、名单或面板不匹配、计算结果非有限时返回错误。
    /// 本步骤独立生效，后续装配失败时保留升星结果。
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

    /// 在场景副本上按本次整队输入覆盖羁绊，再安装装备和角色。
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
                    let unit = def.create_unit(UnitId(i));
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
        scene.validate_declared_order()?;
        if lineup.iter().any(|b| b.technique_uses > 0 && !b.technique) {
            for b in lineup.to_mut() {
                b.technique |= b.technique_uses > 0;
            }
        }
        let mut slots = vec![None; scene.allies.len()];
        let mut team = Team {
            base_ids: BTreeMap::new(),
            form_ids: BTreeMap::new(),
            ranks: Vec::new(),
            input,
            elements: BTreeMap::new(),
            damage_carry: BTreeMap::new(),
            stars: BTreeMap::new(),
            break_profiles: BTreeMap::new(),
            paths: BTreeMap::new(),
            technique_counts: BTreeMap::new(),
            equipment_ids: Vec::new(),
            equipment_counts: BTreeMap::new(),
        };
        if !team.input.level_base_attack.is_finite() || team.input.level_base_attack < 0. {
            return Err("invalid level base attack".into());
        }
        for (id, score) in &team.input.scores {
            if id.index() >= slots.len()
                || !score.carry_weight.is_finite()
                || !score.max_skill_tag_weight.is_finite()
                || !score.damage_carry.is_finite()
                || score
                    .damage_need_no_crit
                    .is_some_and(|x| !(0.0..=1.0).contains(&x))
                || score
                    .damage_need_attack
                    .is_some_and(|x| !x.is_finite() || x < 0.)
            {
                return Err(format!("invalid ally score for {id:?}"));
            }
        }
        let mut definitions = vec![None; slots.len()];
        for (n, build) in lineup.iter().enumerate() {
            let i = build.owner.index();
            let slot = slots
                .get_mut(i)
                .ok_or_else(|| format!("unknown lineup owner {:?}", build.owner))?;
            if slot.replace(build).is_some() {
                return Err(format!("duplicate lineup owner {:?}", build.owner));
            }
            build.validate()?;
            if let Some(&unit) = units.get(n) {
                catalog.validate(unit)?;
                definitions[i] = Some(unit);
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
        team.input.phainon_flame =
            crate::content::currency_wars::characters::destruction::phainon::entry::battle_flame(
                &slots,
                team.input.phainon_flame,
                |i| m.line_row(i),
            )?;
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
                        continue;
                    }
                    (CharacterForm::Back, BattleRow::Front) => character_registration(reg.base_id)
                        .ok_or_else(|| format!("missing base character {}", reg.base_id))?,
                    _ => reg,
                };
                team.elements.insert(build.owner, reg.element);
                team.form_ids.insert(build.owner, build.id);
                if build.technique {
                    team.technique_counts
                        .insert(build.owner, build.technique_uses.max(1));
                }
                team.stars.insert(build.owner, build.stars);
                if let Some(profile) = build.break_damage {
                    team.break_profiles.insert(build.owner, profile);
                }
                if let Some(path) = reg.path {
                    team.paths.insert(build.owner, path);
                }
                team.equipment_ids.extend_from_slice(&build.equipment_ids);
                team.equipment_counts
                    .insert(build.owner, build.equipment_ids.len());
                registered.push((i, build, reg));
            }
        }
        let entities = super::identity::Entities::bind(
            scene,
            &mut team.input,
            registered.iter().map(|&(_, build, reg)| (build.owner, reg)),
        )?;
        for &(_, build, _) in &registered {
            build.sync_equipment_count(&mut scene.mechanics);
        }
        let mut locked = None;
        for index in 0..slots.len() {
            if !scene.is_participant(index) {
                continue;
            }
            let owner = scene.allies[index].id;
            // 反向站位的后台角色按实际出战的本体读取标签。
            let tag = registered
                .iter()
                .find(|(i, _, _)| *i == index)
                .and_then(|(_, _, reg)| super::automatic::season_damage_carry(reg.id));
            team.damage_carry.insert(owner, tag);
            for item in items(index) {
                let guard = locked.get_or_insert_with(|| EquipmentLineup::capture(scene));
                equip(scene, index, item)?;
                guard.validate(scene)?;
            }
        }
        let m = &scene.mechanics;
        if !m.currency_wars.is_empty() && m.currency_wars.len() != slots.len() {
            return Err("currency wars panels must match allies".into());
        }
        if m.currency_wars.is_empty()
            && (team.input.anaxa_chimera_stars != 0 || team.input.evernight_chimera_stars != 0)
        {
            return Err("chimera bonuses require currency wars panels".into());
        }
        crate::content::currency_wars::characters::erudition::anaxa::install_chimera(
            setup::participant_panels_mut(&scene.allies, &mut scene.mechanics),
            &team,
        )?;
        crate::content::currency_wars::characters::remembrance::evernight::install_chimera(
            setup::participant_panels_mut(&scene.allies, &mut scene.mechanics),
            &team,
        )?;
        for &(i, build, reg) in &registered {
            team.base_ids.insert(build.owner, reg.base_id);
            team.ranks.push((reg.base_id, build.eidolons));
            scene.prepare_character(i, build, reg)?;
            let row = scene.mechanics.ally_row(i);
            super::automatic::register_tags(&mut scene.mechanics, build, reg, row);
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
        crate::content::currency_wars::healing_trait::install(scene, &team)?;
        for &(i, build, reg) in &registered {
            let mut setup = scene.character_setup(i, &entities, &mut moment, &mut after_install);
            (reg.install)(&mut setup, build, reg, &team)?;
        }
        let mut units: Vec<_> = scene.allies.iter().map(|u| (u.id, None)).collect();
        for (i, build, reg) in registered {
            units[i].1 =
                Some(catalog.install(scene, i, build, reg, definitions[i], &mut after_install)?);
        }
        scene.mechanics.characters.units = units;
        for (owner, link) in std::mem::take(&mut after_install.character_links) {
            let i = owner.index();
            let build = slots[i].ok_or_else(|| format!("missing build for {owner:?}"))?;
            let mut setup = scene.character_setup(i, &entities, &mut moment, &mut after_install);
            link(&mut setup, build, &team)?;
        }
        if !after_install.character_links.is_empty() {
            return Err("nested character equipment callback".into());
        }
        let mut links = scene.team_link_setup(&team);
        for link in after_install.links.drain(..) {
            link(&mut links)?;
        }
        if let Some(pair) = &team.input.twin_dragons {
            links.bind_twin_dragons(&lineup, pair, &team.input.imbibitor_lunae)?;
        }
        crate::content::currency_wars::break_trait::install(scene, &team)?;
        team.install_global_skills(scene, &slots)?;
        scene.install_team_moment(moment)?;
        for &owner in team.damage_carry.keys() {
            let score = team.input.scores.get(&owner);
            let profile = scene.mechanics.auto_profiles.entry(owner).or_default();
            profile.power_weight = score.map(|s| s.carry_weight);
            profile.elation_path = team.paths.get(&owner).map(|p| *p == CharacterPath::Elation);
            profile.damage_carry = team.damage_carry_for(owner);
            profile.skill_weight = score.map(|s| s.max_skill_tag_weight);
            profile.eidolons = slots[owner.index()].map(|b| b.eidolons);
        }
        super::automatic::register_target_flags(&mut scene.mechanics);
        after_install.finish_listeners(&mut scene.mechanics.triggers)?;
        scene.validate_lineup_ids()?;
        scene.finish_memosprite_panels(first_sprite);
        *self = draft;
        Ok(())
    }
}

/// 首件装备生效前记录阵容。面板数值和其他变量仍可由装备调整。
struct EquipmentLineup {
    members: Vec<(UnitId, Option<u64>)>,
    positions: Vec<BattlePosition>,
    panels: Vec<(BattleRow, u8)>,
    roster_only: std::collections::BTreeSet<usize>,
    traits: Vec<LineupTrait>,
}

impl EquipmentLineup {
    fn count(m: &Mechanics, owner: UnitId) -> Option<u64> {
        m.dynamic_values
            .get(&owner)?
            .get(&CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT.into())
            .map(|value| value.to_bits())
    }

    fn capture(scene: &Scenario) -> Self {
        let m = &scene.mechanics;
        Self {
            members: scene
                .allies
                .iter()
                .map(|unit| (unit.id, Self::count(m, unit.id)))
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
            if Self::count(m, *owner) != *count {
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
            .prepare_element(unit.id, &self.waves, reg.element);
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

    pub(super) fn prepare_element(&mut self, owner: UnitId, waves: &[Vec<Unit>], element: Element) {
        let blank = || ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        };
        let profiles = &mut self.element_profiles;
        profiles
            .entry(owner)
            .or_insert_with(blank)
            .damage_bonus
            .entry(element)
            .or_insert(0.);
        // 每波每个实例独立补齐元素抗性，保留手写场景为该实例指定的值。
        for foe in waves.iter().flatten() {
            profiles
                .entry(foe.id)
                .or_insert_with(blank)
                .resistance
                .entry(element)
                .or_insert(foe.stats.resistance);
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
