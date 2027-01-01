use super::update_count;
use crate::{CharacterId, RunState, UnitId, traits::TraitId};

#[derive(Clone, Copy, Debug)]
pub(super) struct Choice {
    character: CharacterId,
    options: [TraitId; 4],
    selected: Option<TraitId>,
    field_stars: u8,
}

impl Choice {
    fn contributes(self, id: TraitId) -> bool {
        match self.field_stars {
            0 => false,
            1 | 2 => self.selected == Some(id),
            _ => self.options.contains(&id),
        }
    }
}

impl super::Traits {
    pub(super) fn imbibitor_contributes(&self, character: CharacterId, id: TraitId) -> bool {
        self.imbibitor
            .is_some_and(|c| c.character == character && c.contributes(id))
    }
}

impl RunState {
    pub(crate) fn imbibitor_is_savior(&self) -> bool {
        self.fielded_imbibitor().is_some_and(|id| {
            self.trait_contribution(self.unit(id).character) == super::Contribution::Savior
        })
    }
    /// 按召唤、连击、治疗、反击顺序返回本场饮月路径。未上阵或救世主生效时为空。上阵但尚未登记或低星缺少选择时返回原因，补齐后可重试。
    pub fn imbibitor_paths(&self) -> Result<Vec<currency_wars_rules::ImbibitorLunaePath>, String> {
        self.checked_imbibitor_paths().map_err(|e| e.to_string())
    }

    pub(crate) fn checked_imbibitor_paths(
        &self,
    ) -> Result<Vec<currency_wars_rules::ImbibitorLunaePath>, crate::route::session::BattleInputError>
    {
        use crate::route::session::BattleInputError;
        use currency_wars_rules::ImbibitorLunaePath::{Combo, Counter, Healing, Summon};
        if self.imbibitor_is_savior() {
            return Ok(Vec::new());
        }
        let Some(choice) = self.traits.imbibitor else {
            return if self.fielded_imbibitor().is_some() {
                Err(BattleInputError::UnregisteredImbibitor)
            } else {
                Ok(Vec::new())
            };
        };
        if matches!(choice.field_stars, 1 | 2) && choice.selected.is_none() {
            return Err(BattleInputError::MissingImbibitorChoice);
        }
        Ok(choice
            .options
            .into_iter()
            .zip([Summon, Combo, Healing, Counter])
            .filter_map(|(id, path)| choice.contributes(id).then_some(path))
            .collect())
    }

    /// 登记本局饮月及召唤、连击、治疗、反击四项羁绊。首次由玩家主动选择。
    pub fn enable_imbibitor(&mut self, character: CharacterId, options: [TraitId; 4]) -> bool {
        if character.index() >= self.catalog.tier_range(4).end
            || self
                .catalog
                .s2_role(character)
                .is_some_and(|role| role != 121302)
            || self.traits.imbibitor.is_some()
            || options.iter().enumerate().any(|(i, id)| {
                id.index() >= self.catalog.trait_count() || options[..i].contains(id)
            })
        {
            return false;
        }
        let choice = Choice {
            character,
            options,
            selected: None,
            field_stars: 0,
        };
        self.traits.imbibitor = Some(choice);
        if let Some(id) = self.fielded_copy(character) {
            self.update_imbibitor(None, Some(id));
            self.sync_trait_effects();
        }
        true
    }

    /// 返回当前可选或改选的四项羁绊。仅一、二星饮月上阵且原有贡献生效时开放。
    pub fn imbibitor_options(&self) -> &[TraitId] {
        if self
            .traits
            .imbibitor
            .is_some_and(|c| self.trait_contribution(c.character) == super::Contribution::Savior)
        {
            return &[];
        }
        match &self.traits.imbibitor {
            Some(choice) if matches!(choice.field_stars, 1 | 2) => &choice.options,
            _ => &[],
        }
    }

    /// 返回饮月当前实际贡献的路径。低星返回已选项，三星起同时返回四项，暂停贡献时为空。
    pub fn imbibitor_traits(&self) -> &[TraitId] {
        if self
            .traits
            .imbibitor
            .is_some_and(|c| self.trait_contribution(c.character) == super::Contribution::Savior)
        {
            return &[];
        }
        match &self.traits.imbibitor {
            Some(choice) if choice.field_stars >= 3 => &choice.options,
            Some(choice) if choice.field_stars > 0 => choice.selected.as_slice(),
            _ => &[],
        }
    }

    /// 从 [`Self::imbibitor_options`] 选择一项并立即同步羁绊。可改选，候选失效时返回 `false` 并保留原选择。
    pub fn choose_imbibitor_trait(&mut self, id: TraitId) -> bool {
        let Some(choice) = self.traits.imbibitor else {
            return false;
        };
        if !self.imbibitor_options().contains(&id) {
            return false;
        }
        self.apply_imbibitor(
            choice,
            Choice {
                selected: Some(id),
                ..choice
            },
        );
        self.sync_trait_effects();
        true
    }

    pub(super) fn update_imbibitor(&mut self, outgoing: Option<UnitId>, incoming: Option<UnitId>) {
        let Some(choice) = self.traits.imbibitor else {
            return;
        };
        let mut next = choice;
        if let Some(unit) = incoming
            .map(|id| self.unit(id))
            .filter(|u| u.character == choice.character)
        {
            next.field_stars = unit.stars;
        } else if outgoing.is_some_and(|id| self.unit(id).character == choice.character) {
            next.field_stars = 0;
        } else {
            return;
        }
        self.apply_imbibitor(choice, next);
    }

    fn apply_imbibitor(&mut self, previous: Choice, next: Choice) {
        self.traits.imbibitor = Some(next);
        let contribution = self.trait_contribution(next.character);
        let mut gained = false;
        for id in next.options {
            let add = next.contributes(id);
            if previous.contributes(id) == add {
                continue;
            }
            gained |= add;
            if self.catalog.get(next.character).innate_traits.contains(&id)
                || self.traits.extra_traits(next.character).contains(&id)
                || self.wears_trait(next.character, id)
            {
                continue;
            }
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                add,
                contribution.members(&self.catalog, id),
            );
        }
        if gained {
            self.return_conflicting_emblems(next.character);
        }
    }
}

#[cfg(test)]
mod tests;
