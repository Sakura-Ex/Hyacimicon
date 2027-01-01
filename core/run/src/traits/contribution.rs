//! 角色每项羁绊对人数的贡献。先去重固有、额外、星徽和个人选择，再应用光环。
use super::{CharacterCatalog, TraitDefinition, TraitId};

pub(crate) const SAVIOR: u32 = 400402;

impl TraitDefinition {
    pub(crate) fn emblem(&self) -> Option<u32> {
        let item = 355_000_000u32.checked_add(self.s2_id?)?;
        crate::generated_run_catalog::star_emblem(item).map(|_| item)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Contribution {
    Normal,
    DoubleEmblems,
    Savior,
    Summoned,
}

impl Contribution {
    pub(super) fn members(self, catalog: &CharacterCatalog, id: TraitId) -> usize {
        match self {
            Self::Normal => 1,
            Self::Summoned => {
                usize::from(catalog.trait_definition(id).kind != super::TraitKind::Spotlight)
            }
            Self::DoubleEmblems => 1 + usize::from(catalog.trait_definition(id).emblem().is_some()),
            Self::Savior => usize::from(catalog.trait_definition(id).s2_id == Some(SAVIOR)),
        }
    }
}
