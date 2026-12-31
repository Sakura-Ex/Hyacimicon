//! 角色每项羁绊对人数的贡献。先去重固有、额外、星徽和个人选择，再应用光环。
use super::{CharacterCatalog, CharacterId, RunState, TraitDefinition, TraitId, update_count};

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

impl RunState {
    // 仅在光环生效或失效时遍历当前角色的原始归属。换位和穿戴仍沿用逐项增减。
    pub(crate) fn change_contribution(
        &mut self,
        ch: CharacterId,
        rule: Contribution,
        active: bool,
    ) {
        if rule == Contribution::Normal
            || !self.character_is_fielded(ch)
            || self
                .twin_dragons()
                .is_some_and(|(_, back)| self.unit(back).character == ch)
        {
            return;
        }
        for i in 0..self.catalog.trait_count() {
            let id = TraitId::from_index(i);
            let amount = rule.members(&self.catalog, id);
            if amount == 1 || (!self.has_non_emblem_trait(ch, id) && !self.wears_trait(ch, id)) {
                continue;
            }
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                active == (amount > 1),
                1,
            );
        }
        self.sync_trait_effects();
    }
}
