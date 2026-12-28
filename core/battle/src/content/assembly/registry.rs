use super::lineup::Team;
use super::*;
use crate::elements::Element;

type ConsoleValidator = fn(&CharacterBuild) -> Result<(), String>;

type Installer = fn(
    &mut CharacterSetup<'_>,
    &CharacterBuild,
    &CharacterRegistration,
    &Team,
) -> Result<(), String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterForm {
    Base,
    FrontReplacement,
    FrontTalent,
    /// 同一玩法编号按已有阵位选择技能组。
    FrontOrBack,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterPath {
    Abundance,
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Preservation,
    Remembrance,
    Elation,
}

#[derive(Clone, Copy, Debug)]
pub struct CharacterRegistration {
    pub id: u32,
    /// 诊断输出使用的中文名。同名玩法形态沿用本体名，具体形态由 `id` 区分。
    #[cfg(feature = "diagnostics")]
    pub name: &'static str,
    pub base_id: u32,
    /// 玩法专属单位可缺少基础角色命途。
    pub path: Option<CharacterPath>,
    pub form: CharacterForm,
    pub element: Element,
    /// 未指定场格或面板时使用的默认阵位。
    pub row: BattleRow,
    /// 支持重复使用入战秘技的阵位，缺省时最多使用一次。
    pub repeated_technique_row: Option<BattleRow>,
    pub(super) growth: Growth,
    pub(super) max_energy: f64,
    pub(super) initial_energy: f64,
    pub(super) install: Installer,
}

/// 形态继承本体的试用等级。玩法可单独指定星级上限和额外养成选项。
#[derive(Clone, Copy, Debug)]
pub(super) struct Growth {
    /// 组装动作前计入全队的战技点上限增量。
    pub(super) skill_point_bonus: fn(&CharacterBuild) -> u8,
    trial_elation: Option<u8>,
    pub(super) max_stars: Option<u8>,
    pub(super) console: Option<ConsoleValidator>,
}

pub(super) const STANDARD: Growth = Growth {
    skill_point_bonus: |_| 0,
    trial_elation: None,
    max_stars: None,
    console: None,
};
const PERFORMER: Growth = Growth {
    trial_elation: Some(8),
    ..STANDARD
};

impl CharacterRegistration {
    /// 白厄的前台形态创建独立变身实体，后台直接使用常驻形态。
    pub(super) fn installs_transformation(&self, row: BattleRow) -> bool {
        self.base_id == PHAINON.base_id && row == BattleRow::Front
    }

    pub(super) fn trial_levels(&self) -> SkillLevels {
        let mut levels = SkillLevels::default();
        if let Some(level) = self.growth.trial_elation {
            levels.elation = level;
        }
        levels
    }
}

const TRAILBLAZER_ELATION: CharacterRegistration = CharacterRegistration {
    id: 8009,
    #[cfg(feature = "diagnostics")]
    name: "开拓者（欢愉·穹）",
    growth: PERFORMER,
    base_id: 8009,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: crate::content::characters::elation::trailblazer::install,
};
const SPARXIE: CharacterRegistration = CharacterRegistration {
    id: 1501,
    #[cfg(feature = "diagnostics")]
    name: "火花",
    growth: PERFORMER,
    base_id: 1501,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: crate::content::characters::elation::sparxie::install,
};
const YAO_GUANG: CharacterRegistration = CharacterRegistration {
    id: 1502,
    #[cfg(feature = "diagnostics")]
    name: "爻光",
    growth: PERFORMER,
    base_id: 1502,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 180.,
    initial_energy: 0.,
    install: crate::content::characters::elation::yao_guang::assembly::install,
};
const PEARL: CharacterRegistration = CharacterRegistration {
    id: 1503,
    #[cfg(feature = "diagnostics")]
    name: "真珠",
    growth: PERFORMER,
    base_id: 1503,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 180.,
    initial_energy: 0.,
    install: crate::content::characters::elation::pearl::install,
};
const EVANESCIA: CharacterRegistration = CharacterRegistration {
    id: 1505,
    #[cfg(feature = "diagnostics")]
    name: "绯英",
    growth: PERFORMER,
    base_id: 1505,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 480.,
    initial_energy: 0.,
    install: crate::content::characters::elation::evanescia::install,
};
const SILVER_WOLF_999: CharacterRegistration = CharacterRegistration {
    id: 1506,
    #[cfg(feature = "diagnostics")]
    name: "银狼LV.999",
    growth: PERFORMER,
    base_id: 1506,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 60.,
    initial_energy: 0.,
    install: crate::content::characters::elation::silver_wolf_999::assembly::install,
};
const AVENTURINE_SP: CharacterRegistration = CharacterRegistration {
    id: 1513,
    #[cfg(feature = "diagnostics")]
    name: "砂金·戏浪",
    growth: PERFORMER,
    base_id: 1513,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::elation::aventurine_sp::assembly::install,
};
const AHA: CharacterRegistration = CharacterRegistration {
    id: 1511,
    #[cfg(feature = "diagnostics")]
    name: "星神★阿哈",
    growth: STANDARD,
    base_id: 1511,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 0.,
    initial_energy: 0.,
    install: crate::content::characters::elation::aha::assembly::install,
};
/// 4.8 AvatarConfig 1407。遐蝶使用新蕊施放终结技，常规能量上限为零。
const CASTORICE: CharacterRegistration = CharacterRegistration {
    id: 1407,
    #[cfg(feature = "diagnostics")]
    name: "遐蝶",
    growth: STANDARD,
    base_id: 1407,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 0.,
    initial_energy: 0.,
    install: crate::content::characters::remembrance::castorice::install,
};

const AGLAEA: CharacterRegistration = CharacterRegistration {
    id: 1402,
    #[cfg(feature = "diagnostics")]
    name: "阿格莱雅",
    growth: STANDARD,
    base_id: 1402,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 350.,
    initial_energy: 0.,
    install: crate::content::characters::remembrance::aglaea::assembly::install,
};

const HIMEKO_DEPARTURE: CharacterRegistration = CharacterRegistration {
    id: 1510,
    #[cfg(feature = "diagnostics")]
    name: "姬子·启行",
    growth: STANDARD,
    base_id: 1510,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 150.,
    initial_energy: 0.,
    install: crate::content::characters::erudition::himeko_departure::install,
};

const EVERNIGHT: CharacterRegistration = CharacterRegistration {
    id: 1413,
    #[cfg(feature = "diagnostics")]
    name: "长夜月",
    growth: STANDARD,
    base_id: 1413,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 240.,
    initial_energy: 0.,
    install: crate::content::characters::remembrance::evernight::install,
};

const CYRENE: CharacterRegistration = CharacterRegistration {
    id: 1415,
    #[cfg(feature = "diagnostics")]
    name: "昔涟",
    growth: STANDARD,
    base_id: 1415,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 27.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::remembrance::cyrene::install(scene, input, team)
    },
};

const ROBIN_SP: CharacterRegistration = CharacterRegistration {
    id: 1512,
    #[cfg(feature = "diagnostics")]
    name: "知更鸟•晴歌",
    growth: STANDARD,
    base_id: 1512,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: crate::content::characters::remembrance::robin_sp::install,
};

const HYACINE: CharacterRegistration = CharacterRegistration {
    id: 1409,
    #[cfg(feature = "diagnostics")]
    name: "风堇",
    growth: STANDARD,
    base_id: 1409,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::remembrance::hyacine::install(scene, input)
    },
};

const MARCH_7TH_HUNT: CharacterRegistration = CharacterRegistration {
    id: 1224,
    #[cfg(feature = "diagnostics")]
    name: "三月七·巡猎",
    growth: STANDARD,
    base_id: 1224,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: crate::content::characters::hunt::march_7th_hunt::install,
};

/// 景元本体。神君在组装时登记为独立行动轴。
const JING_YUAN: CharacterRegistration = CharacterRegistration {
    id: 1204,
    #[cfg(feature = "diagnostics")]
    name: "景元",
    growth: STANDARD,
    base_id: 1204,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::erudition::jing_yuan::install,
};

/// 托帕持有技能和能量，账账作为该实例的独立召唤物行动。
const TOPAZ: CharacterRegistration = CharacterRegistration {
    id: 1112,
    #[cfg(feature = "diagnostics")]
    name: "托帕&账账",
    growth: STANDARD,
    base_id: 1112,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::hunt::topaz::install,
};

/// 强化瓦尔特本体与 S2 形态共用虚数属性、虚无命途和能量上限。
const WELT: CharacterRegistration = CharacterRegistration {
    id: 1004,
    #[cfg(feature = "diagnostics")]
    name: "瓦尔特",
    growth: STANDARD,
    base_id: 1004,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::welt::install,
};

/// 海瑟音本体。S2 前后台共用物理属性、虚无命途与能量上限。
const HYSILENS: CharacterRegistration = CharacterRegistration {
    id: 1410,
    #[cfg(feature = "diagnostics")]
    name: "海瑟音",
    growth: STANDARD,
    base_id: 1410,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::hysilens::install,
};

const KAFKA: CharacterRegistration = CharacterRegistration {
    id: 1005,
    #[cfg(feature = "diagnostics")]
    name: "卡芙卡",
    growth: STANDARD,
    base_id: 1005,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::kafka::assembly::install,
};

const CLARA: CharacterRegistration = CharacterRegistration {
    id: 1107,
    #[cfg(feature = "diagnostics")]
    name: "克拉拉",
    growth: STANDARD,
    base_id: 1107,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::clara::install(scene, input)
    },
};

const IMBIBITOR_LUNAE: CharacterRegistration = CharacterRegistration {
    id: 1213,
    #[cfg(feature = "diagnostics")]
    name: "丹恒·饮月",
    growth: STANDARD,
    base_id: 1213,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::imbibitor_lunae::install(scene, input)
    },
};

const XUEYI: CharacterRegistration = CharacterRegistration {
    id: 1214,
    #[cfg(feature = "diagnostics")]
    name: "雪衣",
    growth: STANDARD,
    base_id: 1214,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::xueyi::install(scene, input)
    },
};

const HANYA: CharacterRegistration = CharacterRegistration {
    id: 1215,
    #[cfg(feature = "diagnostics")]
    name: "寒鸦",
    growth: STANDARD,
    base_id: 1215,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::harmony::hanya::install(scene, input, team)
    },
};

const TRIBBIE: CharacterRegistration = CharacterRegistration {
    id: 1403,
    #[cfg(feature = "diagnostics")]
    name: "缇宝",
    growth: STANDARD,
    base_id: 1403,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::harmony::tribbie::install(scene, input, &team.input)
    },
};

const PHAINON: CharacterRegistration = CharacterRegistration {
    id: 1408,
    #[cfg(feature = "diagnostics")]
    name: "白厄",
    growth: STANDARD,
    base_id: 1408,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 12.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::phainon::install(scene, input, 0.)
    },
};

const AVENTURINE: CharacterRegistration = CharacterRegistration {
    id: 1304,
    #[cfg(feature = "diagnostics")]
    name: "砂金",
    growth: STANDARD,
    base_id: 1304,
    repeated_technique_row: Some(BattleRow::Front),
    path: Some(CharacterPath::Preservation),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::preservation::aventurine::install(scene, input)
    },
};

/// 4.8.0 白露本体。战技和天赋在三魂升级，普攻和终结技在五魂升级。
const BAILU: CharacterRegistration = CharacterRegistration {
    id: 1211,
    #[cfg(feature = "diagnostics")]
    name: "白露",
    growth: STANDARD,
    base_id: 1211,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: |scene, build, _, _| {
        crate::content::characters::abundance::bailu::install(scene, build)
    },
};

/// 4.8 AvatarConfig 1105。两种站位共享 90 点能量上限。
const NATASHA: CharacterRegistration = CharacterRegistration {
    id: 1105,
    #[cfg(feature = "diagnostics")]
    name: "娜塔莎",
    growth: STANDARD,
    base_id: 1105,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 90.,
    initial_energy: 0.,
    install: |scene, build, _, _| {
        crate::content::characters::abundance::natasha::install(scene, build)
    },
};
const LUOCHA: CharacterRegistration = CharacterRegistration {
    id: 1203,
    #[cfg(feature = "diagnostics")]
    name: "罗刹",
    growth: STANDARD,
    base_id: 1203,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::abundance::luocha::install(scene, input, &team.input)
    },
};
const BOOTHILL: CharacterRegistration = CharacterRegistration {
    id: 1315,
    #[cfg(feature = "diagnostics")]
    name: "波提欧",
    growth: STANDARD,
    base_id: 1315,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 115.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::hunt::boothill::install(
            scene,
            input,
            team.input.boothill_pocket,
            None,
        )
    },
};
const FEIXIAO: CharacterRegistration = CharacterRegistration {
    id: 1220,
    #[cfg(feature = "diagnostics")]
    name: "飞霄",
    growth: STANDARD,
    base_id: 1220,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 12.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::hunt::feixiao::Skills::new(input).install(scene)
    },
};
const FUGUE: CharacterRegistration = CharacterRegistration {
    id: 1225,
    #[cfg(feature = "diagnostics")]
    name: "忘归人",
    growth: STANDARD,
    base_id: 1225,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::fugue::install,
};
const DAHLIA: CharacterRegistration = CharacterRegistration {
    id: 1321,
    #[cfg(feature = "diagnostics")]
    name: "大丽花",
    growth: STANDARD,
    base_id: 1321,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::dahlia::install,
};
/// 赛飞儿本体和货币战争后台共用量子属性、虚无命途及 130 点能量上限。
const CIPHER: CharacterRegistration = CharacterRegistration {
    id: 1406,
    #[cfg(feature = "diagnostics")]
    name: "赛飞儿",
    growth: STANDARD,
    base_id: 1406,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::cipher::install,
};
const GUINAIFEN: CharacterRegistration = CharacterRegistration {
    id: 1210,
    #[cfg(feature = "diagnostics")]
    name: "桂乃芬",
    growth: STANDARD,
    base_id: 1210,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::guinaifen::install,
};
const BLACK_SWAN: CharacterRegistration = CharacterRegistration {
    id: 1307,
    #[cfg(feature = "diagnostics")]
    name: "黑天鹅",
    growth: STANDARD,
    base_id: 1307,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::black_swan::install,
};
const JIAOQIU: CharacterRegistration = CharacterRegistration {
    id: 1218,
    #[cfg(feature = "diagnostics")]
    name: "椒丘",
    growth: STANDARD,
    base_id: 1218,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::jiaoqiu::install,
};
const LINGSHA: CharacterRegistration = CharacterRegistration {
    id: 1222,
    #[cfg(feature = "diagnostics")]
    name: "灵砂",
    growth: STANDARD,
    base_id: 1222,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: crate::content::characters::abundance::lingsha::install,
};
const HUOHUO: CharacterRegistration = CharacterRegistration {
    id: 1217,
    #[cfg(feature = "diagnostics")]
    name: "藿藿",
    growth: STANDARD,
    base_id: 1217,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::abundance::huohuo::install_front(scene, input, team)
    },
};

const FU_XUAN: CharacterRegistration = CharacterRegistration {
    id: 1208,
    #[cfg(feature = "diagnostics")]
    name: "符玄",
    growth: STANDARD,
    base_id: 1208,
    repeated_technique_row: None,
    path: Some(CharacterPath::Preservation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 135.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::preservation::fu_xuan::install(scene, input)
    },
};

const RAPPA: CharacterRegistration = CharacterRegistration {
    id: 1317,
    #[cfg(feature = "diagnostics")]
    name: "乱破",
    growth: STANDARD,
    base_id: 1317,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::erudition::rappa::install(scene, input)
    },
};

const JINGLIU: CharacterRegistration = CharacterRegistration {
    id: 1212,
    #[cfg(feature = "diagnostics")]
    name: "镜流",
    growth: STANDARD,
    base_id: 1212,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::jingliu::install(scene, input)
    },
};

const BLADE: CharacterRegistration = CharacterRegistration {
    id: 1205,
    #[cfg(feature = "diagnostics")]
    name: "刃",
    growth: STANDARD,
    base_id: 1205,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: |scene, input, _, _| {
        crate::content::characters::destruction::blade::install(scene, input, false)
    },
};

const ACHERON: CharacterRegistration = CharacterRegistration {
    id: 1308,
    #[cfg(feature = "diagnostics")]
    name: "黄泉",
    growth: STANDARD,
    base_id: 1308,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 9.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::acheron::install,
};

const BLADE_SP: CharacterRegistration = CharacterRegistration {
    id: 1507,
    #[cfg(feature = "diagnostics")]
    name: "千冶·刃",
    growth: STANDARD,
    base_id: 1507,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: crate::content::characters::nihility::blade_sp::install,
};

const SERVAL: CharacterRegistration = CharacterRegistration {
    id: 1103,
    #[cfg(feature = "diagnostics")]
    name: "希露瓦",
    growth: STANDARD,
    base_id: 1103,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: crate::content::characters::erudition::serval::install,
};

const JADE: CharacterRegistration = CharacterRegistration {
    id: 1314,
    #[cfg(feature = "diagnostics")]
    name: "翡翠",
    growth: STANDARD,
    base_id: 1314,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, input, _, team| {
        crate::content::characters::erudition::jade::install(scene, input, &team.input)
    },
};

const ASHVEIL: CharacterRegistration = CharacterRegistration {
    id: 1504,
    #[cfg(feature = "diagnostics")]
    name: "不死途",
    growth: STANDARD,
    base_id: 1504,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 150.,
    initial_energy: 0.,
    install: |scene, input, _, _| crate::content::characters::hunt::ashveil::install(scene, input),
};

/// 万敌的终结技能量与天赋充能独立结算。
const MYDEI: CharacterRegistration = CharacterRegistration {
    id: 1404,
    #[cfg(feature = "diagnostics")]
    name: "万敌",
    base_id: 1404,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: |scene, build, _, _| {
        crate::content::characters::destruction::mydei::install(scene, build)
    },
};

/// 云璃最多储存两次终结技的能量，每次消耗由动作声明。
const YUNLI: CharacterRegistration = CharacterRegistration {
    id: 1221,
    #[cfg(feature = "diagnostics")]
    name: "云璃",
    growth: STANDARD,
    base_id: 1221,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 240.,
    initial_energy: 0.,
    install: |scene, build, _, _| {
        crate::content::characters::destruction::yunli::install(scene, build)
    },
};

/// 强化花火沿用账号角色编号，技能等级和星魂取强化技能组。
const SPARKLE: CharacterRegistration = CharacterRegistration {
    id: 1306,
    #[cfg(feature = "diagnostics")]
    name: "花火",
    base_id: 1306,
    growth: Growth {
        skill_point_bonus: crate::content::characters::harmony::sparkle::skill_point_bonus,
        ..STANDARD
    },
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: |scene, build, _, team| {
        crate::content::characters::harmony::sparkle::install_with(scene, build, team, vec![])
    },
};

/// 知更鸟的本体与 S2 前台共享养成和能量上限。
const ROBIN: CharacterRegistration = CharacterRegistration {
    id: 1309,
    #[cfg(feature = "diagnostics")]
    name: "知更鸟",
    base_id: 1309,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: |scene, build, _, _| crate::content::characters::harmony::robin::install(scene, build),
};

const FIREFLY: CharacterRegistration = CharacterRegistration {
    id: 1310,
    #[cfg(feature = "diagnostics")]
    name: "流萤",
    base_id: 1310,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 240.,
    initial_energy: 0.,
    install: |scene, build, _, _| {
        crate::content::characters::destruction::firefly::install(scene, build)
    },
};

/// 星期日本体和 S2 前后台共用能量上限，玩法初始能量取自 GridFightRoleStar。
const SUNDAY: CharacterRegistration = CharacterRegistration {
    id: 1313,
    #[cfg(feature = "diagnostics")]
    name: "星期日",
    base_id: 1313,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: |scene, build, _, team| {
        crate::content::characters::harmony::sunday::install_with(scene, build, team, None)
    },
};

/// 大黑塔本体与 S2 前台共用技能等级、能量上限与冰属性。
const THE_HERTA: CharacterRegistration = CharacterRegistration {
    id: 1401,
    #[cfg(feature = "diagnostics")]
    name: "大黑塔",
    base_id: 1401,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 220.,
    initial_energy: 0.,
    install: |scene, build, _, team| {
        crate::content::characters::erudition::the_herta::install_with(scene, build, team, None)
    },
};

const ANAXA: CharacterRegistration = CharacterRegistration {
    id: 1405,
    #[cfg(feature = "diagnostics")]
    name: "那刻夏",
    base_id: 1405,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, build, _, team| {
        crate::content::characters::erudition::anaxa::install_with(scene, build, team)
    },
};

const CERYDRA: CharacterRegistration = CharacterRegistration {
    id: 1412,
    #[cfg(feature = "diagnostics")]
    name: "刻律德菈",
    base_id: 1412,
    growth: STANDARD,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: |scene, build, _, team| {
        crate::content::characters::harmony::cerydra::install_with(scene, build, team, None)
    },
};

pub static CHARACTER_REGISTRY: &[CharacterRegistration] = &[
    CERYDRA,
    CharacterRegistration {
        id: 141202,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::harmony::cerydra::install,
        ..CERYDRA
    },
    ANAXA,
    CharacterRegistration {
        id: 140502,
        form: CharacterForm::FrontTalent,
        initial_energy: 70.,
        install: crate::content::currency_wars::characters::erudition::anaxa::install,
        ..ANAXA
    },
    THE_HERTA,
    CharacterRegistration {
        id: 140102,
        form: CharacterForm::FrontTalent,
        initial_energy: 110.,
        install: crate::content::currency_wars::characters::erudition::the_herta::install,
        ..THE_HERTA
    },
    SUNDAY,
    CharacterRegistration {
        id: 131302,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::harmony::sunday::install,
        ..SUNDAY
    },
    FIREFLY,
    CharacterRegistration {
        id: 131002,
        form: CharacterForm::FrontReplacement,
        initial_energy: 120.,
        install: |scene, build, _, _| {
            crate::content::currency_wars::characters::destruction::firefly::install(scene, build)
        },
        ..FIREFLY
    },
    ROBIN,
    CharacterRegistration {
        id: 130902,
        form: CharacterForm::FrontReplacement,
        initial_energy: 80.,
        install: crate::content::currency_wars::characters::harmony::robin::install,
        ..ROBIN
    },
    SPARKLE,
    CharacterRegistration {
        id: 130602,
        form: CharacterForm::FrontReplacement,
        initial_energy: 55.,
        install: crate::content::currency_wars::characters::harmony::sparkle::install,
        ..SPARKLE
    },
    MYDEI,
    CharacterRegistration {
        id: 140402,
        form: CharacterForm::FrontOrBack,
        initial_energy: 80.,
        install: crate::content::currency_wars::characters::destruction::mydei::install,
        ..MYDEI
    },
    YUNLI,
    CharacterRegistration {
        id: 122102,
        form: CharacterForm::FrontOrBack,
        initial_energy: 120.,
        install: crate::content::currency_wars::characters::destruction::yunli_front::install,
        ..YUNLI
    },
    BAILU,
    CharacterRegistration {
        id: 121102,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 50.,
        install: crate::content::currency_wars::characters::abundance::install_bailu,
        ..BAILU
    },
    NATASHA,
    CharacterRegistration {
        id: 110502,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 60.,
        install: crate::content::currency_wars::characters::abundance::install_natasha,
        ..NATASHA
    },
    AVENTURINE,
    CharacterRegistration {
        id: 130402,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::preservation::aventurine::install(
                scene,
                input,
                &team.input,
            )
        },
        ..AVENTURINE
    },
    LUOCHA,
    CharacterRegistration {
        id: 120302,
        form: CharacterForm::FrontOrBack,
        initial_energy: 50.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::abundance::luocha::install(scene, input, &team.input)
        },
        ..LUOCHA
    },
    BOOTHILL,
    CharacterRegistration {
        id: 131502,
        form: CharacterForm::FrontTalent,
        initial_energy: 57.5,
        install: crate::content::currency_wars::characters::hunt::boothill::install,
        ..BOOTHILL
    },
    FEIXIAO,
    CharacterRegistration {
        id: 122002,
        form: CharacterForm::FrontReplacement,
        install: crate::content::currency_wars::characters::hunt::feixiao::install,
        ..FEIXIAO
    },
    FUGUE,
    CharacterRegistration {
        id: 122502,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::nihility::fugue::install,
        ..FUGUE
    },
    DAHLIA,
    CharacterRegistration {
        id: 132102,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::nihility::dahlia::install,
        ..DAHLIA
    },
    CIPHER,
    CharacterRegistration {
        id: 140602,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::nihility::cipher::install,
        ..CIPHER
    },
    GUINAIFEN,
    CharacterRegistration {
        id: 121002,
        form: CharacterForm::FrontOrBack,
        initial_energy: 60.,
        install: crate::content::currency_wars::characters::nihility::guinaifen::install,
        ..GUINAIFEN
    },
    BLACK_SWAN,
    CharacterRegistration {
        id: 130702,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 60.,
        install: crate::content::currency_wars::characters::nihility::black_swan::install,
        ..BLACK_SWAN
    },
    JIAOQIU,
    CharacterRegistration {
        id: 121802,
        form: CharacterForm::FrontReplacement,
        initial_energy: 50.,
        install: crate::content::currency_wars::characters::nihility::jiaoqiu::install,
        ..JIAOQIU
    },
    LINGSHA,
    CharacterRegistration {
        id: 122202,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: crate::content::currency_wars::characters::abundance::lingsha::install,
        ..LINGSHA
    },
    HUOHUO,
    CharacterRegistration {
        id: 121702,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::abundance::huohuo::install(scene, input, team)
        },
        ..HUOHUO
    },
    FU_XUAN,
    CharacterRegistration {
        id: 120802,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 67.5,
        install: |scene, input, _, _| {
            crate::content::currency_wars::characters::preservation::fu_xuan::install(scene, input)
        },
        ..FU_XUAN
    },
    RAPPA,
    CharacterRegistration {
        id: 131702,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 70.0,
        install: |scene, input, _, _| {
            crate::content::currency_wars::characters::erudition::rappa::install(scene, input)
        },
        ..RAPPA
    },
    JINGLIU,
    CharacterRegistration {
        id: 121202,
        form: CharacterForm::FrontOrBack,
        initial_energy: 70.,
        install: |scene, input, _, _| {
            crate::content::currency_wars::characters::destruction::jingliu::install(scene, input)
        },
        ..JINGLIU
    },
    BLADE,
    CharacterRegistration {
        id: 120502,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: |scene, input, _, _| {
            crate::content::currency_wars::characters::destruction::blade::install(scene, input)
        },
        ..BLADE
    },
    ACHERON,
    CharacterRegistration {
        id: 130802,
        form: CharacterForm::FrontTalent,
        install: crate::content::currency_wars::characters::nihility::acheron::install,
        ..ACHERON
    },
    BLADE_SP,
    CharacterRegistration {
        id: 150702,
        form: CharacterForm::FrontOrBack,
        initial_energy: 80.,
        install: crate::content::currency_wars::characters::nihility::blade_sp::install,
        ..BLADE_SP
    },
    TRAILBLAZER_ELATION,
    CharacterRegistration {
        id: 8010,
        #[cfg(feature = "diagnostics")]
        name: "开拓者（欢愉·星）",
        base_id: 8010,
        ..TRAILBLAZER_ELATION
    },
    CharacterRegistration {
        id: 800902,
        #[cfg(feature = "diagnostics")]
        name: "开拓者（欢愉）",
        form: CharacterForm::FrontOrBack,
        initial_energy: 80.,
        install: crate::content::currency_wars::characters::elation::trailblazer::install,
        ..TRAILBLAZER_ELATION
    },
    SPARXIE,
    CharacterRegistration {
        id: 150102,
        form: CharacterForm::FrontOrBack,
        initial_energy: 80.,
        install: crate::content::currency_wars::characters::elation::sparxie::install,
        ..SPARXIE
    },
    YAO_GUANG,
    CharacterRegistration {
        id: 150202,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 90.,
        install: crate::content::currency_wars::characters::elation::yao_guang::install,
        ..YAO_GUANG
    },
    PEARL,
    CharacterRegistration {
        id: 150302,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 90.,
        install: crate::content::currency_wars::characters::elation::pearl::install,
        ..PEARL
    },
    EVANESCIA,
    CharacterRegistration {
        id: 150502,
        form: CharacterForm::FrontOrBack,
        initial_energy: 240.,
        install: crate::content::currency_wars::characters::elation::evanescia::install,
        ..EVANESCIA
    },
    SILVER_WOLF_999,
    CharacterRegistration {
        id: 150602,
        growth: Growth {
            console: Some(
                crate::content::currency_wars::characters::elation::silver_wolf_999::validate_console,
            ),
            ..SILVER_WOLF_999.growth
        },
        form: CharacterForm::FrontTalent,
        row: BattleRow::Front,
        initial_energy: 30.,
        install: crate::content::currency_wars::characters::elation::silver_wolf_999::install,
        ..SILVER_WOLF_999
    },
    AVENTURINE_SP,
    CharacterRegistration {
        id: 151302,
        form: CharacterForm::FrontTalent,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::elation::aventurine_sp::install,
        ..AVENTURINE_SP
    },
    AHA,
    CharacterRegistration {
        id: 151112,
        form: CharacterForm::FrontReplacement,
        install: crate::content::currency_wars::characters::elation::aha::install,
        ..AHA
    },
    CharacterRegistration {
        id: 151122,
        form: CharacterForm::FrontReplacement,
        install: crate::content::currency_wars::characters::elation::aha::install,
        ..AHA
    },
    CharacterRegistration {
        id: 151132,
        form: CharacterForm::FrontReplacement,
        install: crate::content::currency_wars::characters::elation::aha::install,
        ..AHA
    },
    SERVAL,
    CharacterRegistration {
        id: 110302,
        form: CharacterForm::FrontReplacement,
        initial_energy: 50.,
        install: crate::content::currency_wars::characters::erudition::serval::install,
        ..SERVAL
    },
    JADE,
    CharacterRegistration {
        id: 131402,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: crate::content::currency_wars::characters::erudition::jade_back::assembly::install,
        ..JADE
    },
    HIMEKO_DEPARTURE,
    CharacterRegistration {
        id: 151002,
        form: CharacterForm::FrontTalent,
        initial_energy: 75.,
        install: crate::content::currency_wars::characters::erudition::himeko_departure::install,
        ..HIMEKO_DEPARTURE
    },
    EVERNIGHT,
    CharacterRegistration {
        id: 141302,
        form: CharacterForm::FrontOrBack,
        initial_energy: 120.,
        install: crate::content::currency_wars::characters::remembrance::evernight::install,
        ..EVERNIGHT
    },
    CYRENE,
    CharacterRegistration {
        id: 141502,
        form: CharacterForm::FrontTalent,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::remembrance::cyrene::install(scene, input, team)
        },
        ..CYRENE
    },
    ROBIN_SP,
    CharacterRegistration {
        id: 151202,
        form: CharacterForm::FrontOrBack,
        initial_energy: 70.,
        install: crate::content::currency_wars::characters::remembrance::robin_sp::install,
        ..ROBIN_SP
    },
    HYACINE,
    CharacterRegistration {
        id: 140902,
        form: CharacterForm::FrontOrBack,
        initial_energy: 70.,
        install: |scene, input, reg, _| {
            crate::content::currency_wars::characters::remembrance::hyacine::install(scene, input, reg)
        },
        ..HYACINE
    },
    CASTORICE,
    // GridFightRoleBasicInfo 与 GridFightRoleStar 140702 共用同一个前后台编号。
    CharacterRegistration {
        id: 140702,
        form: CharacterForm::FrontOrBack,
        install: |scene, input, reg, team| {
            use crate::content::currency_wars::characters::remembrance::castorice;
            match scene.row() {
                BattleRow::Front => castorice::install(scene, input, reg, team),
                BattleRow::Back => castorice::back::install(scene, input, reg, team),
            }
        },
        ..CASTORICE
    },
    AGLAEA,
    CharacterRegistration {
        id: 140202,
        form: CharacterForm::FrontTalent,
        initial_energy: 330.,
        install: crate::content::currency_wars::characters::remembrance::aglaea::install,
        ..AGLAEA
    },
    ASHVEIL,
    CharacterRegistration {
        id: 150402,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 75.,
        install: crate::content::currency_wars::characters::hunt::ashveil_back::assembly::install,
        ..ASHVEIL
    },
    JING_YUAN,
    CharacterRegistration {
        id: 120402,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::erudition::jing_yuan::install,
        ..JING_YUAN
    },
    MARCH_7TH_HUNT,
    CharacterRegistration {
        id: 122402,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 55.,
        install: crate::content::currency_wars::characters::hunt::march_7th_hunt::install,
        ..MARCH_7TH_HUNT
    },
    TOPAZ,
    CharacterRegistration {
        id: 111202,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: crate::content::currency_wars::characters::hunt::topaz::install,
        ..TOPAZ
    },
    WELT,
    CharacterRegistration {
        id: 100402,
        form: CharacterForm::FrontOrBack,
        initial_energy: 60.,
        install: crate::content::currency_wars::characters::nihility::welt::install,
        ..WELT
    },
    HYSILENS,
    CharacterRegistration {
        id: 141002,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: crate::content::currency_wars::characters::nihility::hysilens::install,
        ..HYSILENS
    },
    KAFKA,
    CharacterRegistration {
        id: 100502,
        form: CharacterForm::FrontReplacement,
        initial_energy: 60.,
        install: crate::content::currency_wars::characters::nihility::kafka::install,
        ..KAFKA
    },
    CLARA,
    CharacterRegistration {
        id: 110702,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::destruction::clara_assembly::install(
                scene,
                input,
                &team.input.svarog,
            )
        },
        ..CLARA
    },
    IMBIBITOR_LUNAE,
    CharacterRegistration {
        id: 121302,
        growth: Growth {
            skill_point_bonus:
                crate::content::currency_wars::characters::destruction::imbibitor_lunae::skill_point_bonus,
            ..IMBIBITOR_LUNAE.growth
        },
        form: CharacterForm::FrontReplacement,
        initial_energy: 70.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::destruction::imbibitor_lunae::install(
                scene,
                input,
                &team.input,
            )
        },
        ..IMBIBITOR_LUNAE
    },
    XUEYI,
    CharacterRegistration {
        id: 121402,
        form: CharacterForm::FrontReplacement,
        initial_energy: 60.,
        install: |scene, input, _, _| {
            crate::content::currency_wars::characters::destruction::xueyi::install(scene, input)
        },
        ..XUEYI
    },
    HANYA,
    CharacterRegistration {
        id: 121502,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::harmony::hanya::install(scene, input, team)
        },
        ..HANYA
    },
    TRIBBIE,
    CharacterRegistration {
        id: 140302,
        form: CharacterForm::FrontOrBack,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::harmony::tribbie::install(scene, input, &team.input)
        },
        ..TRIBBIE
    },
    PHAINON,
    CharacterRegistration {
        id: currency_wars_rules::PHAINON_ROLE,
        growth: Growth {
            max_stars: Some(4),
            ..PHAINON.growth
        },
        form: CharacterForm::FrontOrBack,
        install: |scene, input, _, team| {
            crate::content::currency_wars::characters::destruction::phainon::install(
                scene,
                input,
                &team.input,
            )
        },
        ..PHAINON
    },
    CharacterRegistration {
        id: 604202,
        #[cfg(feature = "diagnostics")]
        name: "帕姆王",
        growth: STANDARD,
        base_id: 6042,
        repeated_technique_row: None,
        path: None,
        form: CharacterForm::Back,
        element: Element::Quantum,
        row: BattleRow::Back,
        max_energy: 120.,
        initial_energy: 60.,
        install: |scene, input, _, _| crate::content::currency_wars::characters::pam::install(scene, input),
    },
    CharacterRegistration {
        id: 141402,
        #[cfg(feature = "diagnostics")]
        name: "丹恒·腾荒",
        growth: STANDARD,
        base_id: 1414,
        repeated_technique_row: None,
        path: Some(CharacterPath::Preservation),
        form: CharacterForm::Back,
        element: Element::Physical,
        row: BattleRow::Back,
        max_energy: 135.,
        initial_energy: 67.5,
        install: crate::content::currency_wars::characters::preservation::permansor_terrae::install,
    },
];

impl Team {
    /// 按账号持有或试用参战资格安装一次月茧。队员与养成输入按同一下标对应，
    /// 保留原始形态编号以区分基础遐蝶和共享基础编号的货币战争棋子。
    pub(super) fn install_global_skills(
        &self,
        scene: &mut Scenario,
        slots: &[Option<&CharacterBuild>],
    ) -> Result<(), String> {
        let owned = self.input.castorice_global_ready;
        let eligible = owned == Some(true)
            || scene.participants().any(|(i, unit)| {
                self.base_ids().get(&unit.id) == Some(&CASTORICE.base_id)
                    && (self.input.castorice_trial
                        || owned.is_none() && slots[i].is_some_and(|b| b.id == CASTORICE.id))
            });
        if eligible {
            crate::content::characters::remembrance::castorice::global::install(scene)?;
        }
        Ok(())
    }
}

/// 按要安装的精确编号取形态，未实现的常规角色不自动切换到玩法形态。
pub fn character_registration(id: u32) -> Option<&'static CharacterRegistration> {
    CHARACTER_REGISTRY.iter().find(|entry| entry.id == id)
}

/// 由账号角色编号列出可用形态，包含仅实现玩法形态的角色。
///
/// ```
/// use battle_core::content::character_forms;
///
/// let mut ids: Vec<_> = character_forms(1505).map(|form| form.id).collect();
/// ids.sort_unstable();
/// assert_eq!(ids, [1505, 150502]);
/// assert_eq!(character_forms(0).count(), 0);
/// ```
pub fn character_forms(base_id: u32) -> impl Iterator<Item = &'static CharacterRegistration> {
    CHARACTER_REGISTRY
        .iter()
        .filter(move |entry| entry.base_id == base_id)
}
