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
    Back,
}

#[derive(Clone, Copy, Debug)]
pub struct CharacterRegistration {
    pub id: u32,
    pub base_id: u32,
    pub form: CharacterForm,
    pub element: Element,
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
