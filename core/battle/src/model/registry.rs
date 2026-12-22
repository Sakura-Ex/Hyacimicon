use super::lineup::Team;
use super::*;
use crate::elements::Element;

type Installer = fn(
    &mut CharacterSetup<'_>,
    usize,
    &CharacterBuild,
    &CharacterRegistration,
    &mut Team,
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
    pub base_id: u32,
    /// 玩法专属单位可缺少基础角色命途。
    pub path: Option<CharacterPath>,
    pub form: CharacterForm,
    pub element: Element,
    /// 未指定场格或面板时使用的默认阵位。
    pub row: BattleRow,
    /// 支持重复使用入战秘技的阵位，缺省时最多使用一次。
    pub repeated_technique_row: Option<BattleRow>,
    pub(super) max_energy: f64,
    pub(super) initial_energy: f64,
    pub(super) install: Installer,
}

// 同一角色各玩法继承基础属性，只有实际可安装的形态进入注册表。
impl CharacterRegistration {
    pub(super) fn trial_levels(&self) -> SkillLevels {
        let mut levels = SkillLevels::default();
        // 4.7 试用欢愉角色按 8 级参演。星神的压轴沿用独立等级。
        if self.path == Some(CharacterPath::Elation) && self.base_id != AHA.base_id {
            levels.elation = 8;
        }
        levels
    }
}

const YAO_GUANG: CharacterRegistration = CharacterRegistration {
    id: 1502,
    base_id: 1502,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 180.,
    initial_energy: 0.,
    install: crate::characters::elation::yao_guang::assembly::install,
};
const SILVER_WOLF_999: CharacterRegistration = CharacterRegistration {
    id: 1506,
    base_id: 1506,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 60.,
    initial_energy: 0.,
    install: crate::characters::elation::silver_wolf_999::assembly::install,
};
const AVENTURINE_SP: CharacterRegistration = CharacterRegistration {
    id: 1513,
    base_id: 1513,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: crate::characters::elation::aventurine_sp::assembly::install,
};
const AHA: CharacterRegistration = CharacterRegistration {
    id: 1511,
    base_id: 1511,
    repeated_technique_row: None,
    path: Some(CharacterPath::Elation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 0.,
    initial_energy: 0.,
    install: crate::characters::elation::aha::assembly::install,
};
const AGLAEA: CharacterRegistration = CharacterRegistration {
    id: 1402,
    base_id: 1402,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 350.,
    initial_energy: 0.,
    install: crate::characters::remembrance::aglaea::assembly::install,
};

const HIMEKO_DEPARTURE: CharacterRegistration = CharacterRegistration {
    id: 1510,
    base_id: 1510,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 150.,
    initial_energy: 0.,
    install: crate::characters::erudition::himeko_departure::install,
};

const CYRENE: CharacterRegistration = CharacterRegistration {
    id: 1415,
    base_id: 1415,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 27.,
    initial_energy: 0.,
    install: |scene, index, input, _, team| {
        use crate::characters::remembrance::cyrene;
        team.after_install.push(cyrene::link_sprites);
        cyrene::install_front(
            scene,
            index,
            input,
            &team.base_ids,
            cyrene::Field {
                base_ratio: 0.12,
                include_back: false,
            },
        )
    },
};

const HYACINE: CharacterRegistration = CharacterRegistration {
    id: 1409,
    base_id: 1409,
    repeated_technique_row: None,
    path: Some(CharacterPath::Remembrance),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::remembrance::hyacine::install_front(scene, index, input)
    },
};

const KAFKA: CharacterRegistration = CharacterRegistration {
    id: 1005,
    base_id: 1005,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: crate::characters::nihility::kafka::assembly::install,
};

const CLARA: CharacterRegistration = CharacterRegistration {
    id: 1107,
    base_id: 1107,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::clara::install(scene, index, input)
    },
};

const IMBIBITOR_LUNAE: CharacterRegistration = CharacterRegistration {
    id: 1213,
    base_id: 1213,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::imbibitor_lunae::install(scene, index, input)
    },
};

const XUEYI: CharacterRegistration = CharacterRegistration {
    id: 1214,
    base_id: 1214,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::xueyi::install(scene, index, input, None)
    },
};

const HANYA: CharacterRegistration = CharacterRegistration {
    id: 1215,
    base_id: 1215,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, team| {
        crate::characters::harmony::hanya::install(scene, index, input, &team.input)
    },
};

const TRIBBIE: CharacterRegistration = CharacterRegistration {
    id: 1403,
    base_id: 1403,
    repeated_technique_row: None,
    path: Some(CharacterPath::Harmony),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: |scene, index, input, _, team| {
        crate::characters::harmony::tribbie::install(scene, index, input, &team.input)
    },
};

const PHAINON: CharacterRegistration = CharacterRegistration {
    id: 1408,
    base_id: 1408,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 12.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::phainon::install(scene, index, input, false)
    },
};

const AVENTURINE: CharacterRegistration = CharacterRegistration {
    id: 1304,
    base_id: 1304,
    repeated_technique_row: Some(BattleRow::Front),
    path: Some(CharacterPath::Preservation),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 110.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::preservation::aventurine::install(scene, index, input)
    },
};

const LUOCHA: CharacterRegistration = CharacterRegistration {
    id: 1203,
    base_id: 1203,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: |scene, index, input, _, team| {
        crate::characters::abundance::luocha::install(scene, index, input, &team.input)
    },
};
const JIAOQIU: CharacterRegistration = CharacterRegistration {
    id: 1218,
    base_id: 1218,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: crate::characters::nihility::jiaoqiu::install,
};
const HUOHUO: CharacterRegistration = CharacterRegistration {
    id: 1217,
    base_id: 1217,
    repeated_technique_row: None,
    path: Some(CharacterPath::Abundance),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::abundance::huohuo::install_front(scene, index, input)
    },
};

const FU_XUAN: CharacterRegistration = CharacterRegistration {
    id: 1208,
    base_id: 1208,
    repeated_technique_row: None,
    path: Some(CharacterPath::Preservation),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 135.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::preservation::fu_xuan::install(scene, index, input)
    },
};

const RAPPA: CharacterRegistration = CharacterRegistration {
    id: 1317,
    base_id: 1317,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Imaginary,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::erudition::rappa::install(scene, index, input)
    },
};

const JINGLIU: CharacterRegistration = CharacterRegistration {
    id: 1212,
    base_id: 1212,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Ice,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::jingliu::install(scene, index, input)
    },
};

const BLADE: CharacterRegistration = CharacterRegistration {
    id: 1205,
    base_id: 1205,
    repeated_technique_row: None,
    path: Some(CharacterPath::Destruction),
    form: CharacterForm::Base,
    element: Element::Wind,
    row: BattleRow::Front,
    max_energy: 130.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::blade::install(scene, index, input, false)
    },
};

const ACHERON: CharacterRegistration = CharacterRegistration {
    id: 1308,
    base_id: 1308,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 9.,
    initial_energy: 0.,
    install: crate::characters::nihility::acheron::install,
};

const BLADE_SP: CharacterRegistration = CharacterRegistration {
    id: 1507,
    base_id: 1507,
    repeated_technique_row: None,
    path: Some(CharacterPath::Nihility),
    form: CharacterForm::Base,
    element: Element::Fire,
    row: BattleRow::Front,
    max_energy: 160.,
    initial_energy: 0.,
    install: crate::characters::nihility::blade_sp::install,
};

const SERVAL: CharacterRegistration = CharacterRegistration {
    id: 1103,
    base_id: 1103,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 100.,
    initial_energy: 0.,
    install: |scene, index, input, registration, _| {
        crate::characters::erudition::serval::install(scene, index, input, registration.form)
    },
};

const JADE: CharacterRegistration = CharacterRegistration {
    id: 1314,
    base_id: 1314,
    repeated_technique_row: None,
    path: Some(CharacterPath::Erudition),
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 140.,
    initial_energy: 0.,
    install: |scene, index, input, _, team| {
        crate::characters::erudition::jade::install(scene, index, input, &team.input)
    },
};

const ASHVEIL: CharacterRegistration = CharacterRegistration {
    id: 1504,
    base_id: 1504,
    repeated_technique_row: None,
    path: Some(CharacterPath::Hunt),
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 150.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::hunt::ashveil::install(scene, index, input)
    },
};

pub static CHARACTER_REGISTRY: &[CharacterRegistration] = &[
    AVENTURINE,
    CharacterRegistration {
        id: 130402,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::preservation::aventurine::install(
                scene,
                index,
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
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::abundance::luocha::install(
                scene,
                index,
                input,
                &team.input,
            )
        },
        ..LUOCHA
    },
    JIAOQIU,
    CharacterRegistration {
        id: 121802,
        form: CharacterForm::FrontReplacement,
        initial_energy: 50.,
        install: crate::currency_wars::characters::nihility::jiaoqiu::install,
        ..JIAOQIU
    },
    HUOHUO,
    CharacterRegistration {
        id: 121702,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::abundance::huohuo::install(
                scene,
                index,
                input,
                &team.input,
            )
        },
        ..HUOHUO
    },
    FU_XUAN,
    CharacterRegistration {
        id: 120802,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 67.5,
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::preservation::fu_xuan::install(scene, index, input)
        },
        ..FU_XUAN
    },
    RAPPA,
    CharacterRegistration {
        id: 131702,
        form: CharacterForm::FrontOrBack,
        row: BattleRow::Back,
        initial_energy: 70.0,
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::erudition::rappa::install(scene, index, input)
        },
        ..RAPPA
    },
    JINGLIU,
    CharacterRegistration {
        id: 121202,
        form: CharacterForm::FrontOrBack,
        initial_energy: 70.,
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::destruction::jingliu::install(scene, index, input)
        },
        ..JINGLIU
    },
    BLADE,
    CharacterRegistration {
        id: 120502,
        form: CharacterForm::FrontOrBack,
        initial_energy: 65.,
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::destruction::blade::install(scene, index, input)
        },
        ..BLADE
    },
    ACHERON,
    CharacterRegistration {
        id: 130802,
        form: CharacterForm::FrontTalent,
        install: crate::currency_wars::characters::nihility::acheron::install,
        ..ACHERON
    },
    BLADE_SP,
    CharacterRegistration {
        id: 150702,
        form: CharacterForm::FrontOrBack,
        initial_energy: 80.,
        install: crate::currency_wars::characters::nihility::blade_sp::install,
        ..BLADE_SP
    },
    YAO_GUANG,
    CharacterRegistration {
        id: 150202,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 90.,
        ..YAO_GUANG
    },
    SILVER_WOLF_999,
    CharacterRegistration {
        id: 150602,
        form: CharacterForm::FrontTalent,
        row: BattleRow::Front,
        initial_energy: 30.,
        ..SILVER_WOLF_999
    },
    AVENTURINE_SP,
    CharacterRegistration {
        id: 151302,
        form: CharacterForm::FrontTalent,
        initial_energy: 65.,
        ..AVENTURINE_SP
    },
    AHA,
    CharacterRegistration {
        id: 151112,
        form: CharacterForm::FrontReplacement,
        ..AHA
    },
    CharacterRegistration {
        id: 151122,
        form: CharacterForm::FrontReplacement,
        ..AHA
    },
    CharacterRegistration {
        id: 151132,
        form: CharacterForm::FrontReplacement,
        ..AHA
    },
    SERVAL,
    CharacterRegistration {
        id: 110302,
        form: CharacterForm::FrontReplacement,
        initial_energy: 50.,
        ..SERVAL
    },
    JADE,
    CharacterRegistration {
        id: 131402,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: crate::currency_wars::characters::erudition::jade_back::assembly::install,
        ..JADE
    },
    HIMEKO_DEPARTURE,
    CharacterRegistration {
        id: 151002,
        form: CharacterForm::FrontTalent,
        initial_energy: 75.,
        ..HIMEKO_DEPARTURE
    },
    CYRENE,
    CharacterRegistration {
        id: 141502,
        form: CharacterForm::FrontTalent,
        install: |scene, index, input, _, team| {
            team.after_install
                .push(crate::characters::remembrance::cyrene::link_sprites);
            crate::currency_wars::characters::remembrance::cyrene::install(
                scene,
                index,
                input,
                &team.base_ids,
            )
        },
        ..CYRENE
    },
    HYACINE,
    CharacterRegistration {
        id: 140902,
        form: CharacterForm::FrontOrBack,
        initial_energy: 70.,
        install: |scene, index, input, reg, _| {
            crate::currency_wars::characters::remembrance::hyacine::install(
                scene, index, input, reg,
            )
        },
        ..HYACINE
    },
    AGLAEA,
    CharacterRegistration {
        id: 140202,
        form: CharacterForm::FrontTalent,
        initial_energy: 330.,
        ..AGLAEA
    },
    ASHVEIL,
    CharacterRegistration {
        id: 150402,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 75.,
        install: crate::currency_wars::characters::hunt::ashveil_back::assembly::install,
        ..ASHVEIL
    },
    KAFKA,
    CharacterRegistration {
        id: 100502,
        form: CharacterForm::FrontReplacement,
        initial_energy: 60.,
        ..KAFKA
    },
    CLARA,
    CharacterRegistration {
        id: 110702,
        form: CharacterForm::FrontOrBack,
        initial_energy: 55.,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::destruction::clara_assembly::install(
                scene,
                index,
                input,
                &team.input.svarog,
            )
        },
        ..CLARA
    },
    IMBIBITOR_LUNAE,
    CharacterRegistration {
        id: 121302,
        form: CharacterForm::FrontReplacement,
        initial_energy: 70.,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::destruction::imbibitor_lunae::install(
                scene,
                index,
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
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::destruction::xueyi::install(scene, index, input)
        },
        ..XUEYI
    },
    HANYA,
    CharacterRegistration {
        id: 121502,
        form: CharacterForm::Back,
        row: BattleRow::Back,
        initial_energy: 70.,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::harmony::hanya::install(
                scene,
                index,
                input,
                &team.input,
            )
        },
        ..HANYA
    },
    TRIBBIE,
    CharacterRegistration {
        id: 140302,
        form: CharacterForm::FrontOrBack,
        install: |scene, index, input, _, team| {
            if input.initial_energy.is_none() && scene.allies[index].initial_energy == 0. {
                scene.allies[index].initial_energy = match scene.mechanics.ally_row(index) {
                    BattleRow::Front => 60.,
                    BattleRow::Back => 90.,
                };
            }
            crate::currency_wars::characters::harmony::tribbie::install(
                scene,
                index,
                input,
                &team.input,
            )
        },
        ..TRIBBIE
    },
    PHAINON,
    CharacterRegistration {
        id: currency_wars_rules::PHAINON_ROLE,
        form: CharacterForm::FrontOrBack,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::destruction::phainon::install(
                scene,
                index,
                input,
                &team.input,
            )
        },
        ..PHAINON
    },
    CharacterRegistration {
        id: 604202,
        base_id: 6042,
        repeated_technique_row: None,
        path: None,
        form: CharacterForm::Back,
        element: Element::Quantum,
        row: BattleRow::Back,
        max_energy: 120.,
        initial_energy: 60.,
        install: |scene, index, input, _, _| {
            crate::currency_wars::characters::pam::install(scene, index, input)
        },
    },
    CharacterRegistration {
        id: 141402,
        base_id: 1414,
        repeated_technique_row: None,
        path: Some(CharacterPath::Preservation),
        form: CharacterForm::Back,
        element: Element::Physical,
        row: BattleRow::Back,
        max_energy: 135.,
        initial_energy: 67.5,
        install: |scene, index, input, _, team| {
            crate::currency_wars::characters::preservation::permansor_terrae::install(
                scene,
                index,
                input,
                &team.input,
                &team.elements,
            )
        },
    },
];

/// 按要安装的精确编号取形态，未实现的常规角色不自动切换到玩法形态。
pub fn character_registration(id: u32) -> Option<&'static CharacterRegistration> {
    CHARACTER_REGISTRY.iter().find(|entry| entry.id == id)
}

/// 由账号角色编号列出可用形态，包含仅实现玩法形态的角色。
pub fn character_forms(base_id: u32) -> impl Iterator<Item = &'static CharacterRegistration> {
    CHARACTER_REGISTRY
        .iter()
        .filter(move |entry| entry.base_id == base_id)
}
