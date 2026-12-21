use super::lineup::Team;
use super::*;
use crate::elements::Element;

type Installer = fn(
    &mut Scenario,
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

#[derive(Clone, Copy, Debug)]
pub struct CharacterRegistration {
    pub id: u32,
    pub base_id: u32,
    pub form: CharacterForm,
    pub element: Element,
    /// 固定阵位。前后台通用形态在没有阵位信息时默认前台。
    pub row: BattleRow,
    pub(super) max_energy: f64,
    pub(super) initial_energy: f64,
    pub(super) install: Installer,
}

// 同一角色各玩法继承基础属性，只有实际可安装的形态进入注册表。
const AHA: CharacterRegistration = CharacterRegistration {
    id: 1511,
    base_id: 1511,
    form: CharacterForm::Base,
    element: Element::Quantum,
    row: BattleRow::Front,
    max_energy: 0.,
    initial_energy: 0.,
    install: Scenario::lineup_aha,
};
const AGLAEA: CharacterRegistration = CharacterRegistration {
    id: 1402,
    base_id: 1402,
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 350.,
    initial_energy: 0.,
    install: Scenario::lineup_aglaea,
};

const HYACINE: CharacterRegistration = CharacterRegistration {
    id: 1409,
    base_id: 1409,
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
    form: CharacterForm::Base,
    element: Element::Thunder,
    row: BattleRow::Front,
    max_energy: 120.,
    initial_energy: 0.,
    install: Scenario::lineup_kafka,
};

const CLARA: CharacterRegistration = CharacterRegistration {
    id: 1107,
    base_id: 1107,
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
    form: CharacterForm::Base,
    element: Element::Physical,
    row: BattleRow::Front,
    max_energy: 12.,
    initial_energy: 0.,
    install: |scene, index, input, _, _| {
        crate::characters::destruction::phainon::install(scene, index, input, false)
    },
};

pub static CHARACTER_REGISTRY: &[CharacterRegistration] = &[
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
    CharacterRegistration {
        id: 131402,
        base_id: 1314,
        form: CharacterForm::Back,
        element: Element::Quantum,
        row: BattleRow::Back,
        max_energy: 140.,
        initial_energy: 70.,
        install: Scenario::lineup_jade,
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
    CharacterRegistration {
        id: 150402,
        base_id: 1504,
        form: CharacterForm::Back,
        element: Element::Thunder,
        row: BattleRow::Back,
        max_energy: 150.,
        initial_energy: 75.,
        install: Scenario::lineup_ashveil,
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
        id: 140802,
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
