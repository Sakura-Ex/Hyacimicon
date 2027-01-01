mod form;
mod s2;

pub use form::{CharacterCost, CharacterForm, PoolEntryId, ShopTier};
pub use s2::S2RoleError;

use crate::traits::{TraitDefinition, TraitId, TraitKind};

/// 由角色定义表签发的角色定义 ID，适用于采用同一角色排列的局面。
///
/// ```compile_fail
/// use run_core::CharacterId;
/// let id = CharacterId(42);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CharacterId(u32);

impl CharacterId {
    /// 读取角色定义表下标。
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// 一个费用组中的角色输入。
#[derive(Clone, Copy, Debug)]
pub struct CharacterSpec {
    pub max_stars: u8,
}

#[derive(Clone, Debug)]
pub struct CharacterDefinition {
    pub skill_ids: Box<[u32]>,
    pub innate_traits: Box<[TraitId]>,
    pub base_cost: u8,
    pub max_stars: u8,
}

#[derive(Debug)]
pub struct CharacterCatalog {
    pub(crate) garden: Option<std::sync::Arc<crate::traits::GardenDefinition>>,
    definitions: Vec<CharacterDefinition>,
    s2_roles: Option<Box<s2::RoleBindings>>,

    offsets: [usize; 6],
    traits: Vec<TraitDefinition>,
    target_rules: Vec<(TraitId, crate::traits::TargetRule)>,
}

impl CharacterCatalog {
    pub fn new(groups: [Vec<CharacterSpec>; 5]) -> Self {
        let mut definitions = Vec::with_capacity(groups.iter().map(Vec::len).sum());
        let mut offsets = [0; 6];
        for (tier, group) in groups.into_iter().enumerate() {
            for spec in group {
                assert!(spec.max_stars > 0, "max_stars must be positive");
                definitions.push(CharacterDefinition {
                    skill_ids: Box::default(),
                    innate_traits: Box::default(),
                    base_cost: tier as u8 + 1,
                    max_stars: spec.max_stars,
                });
            }
            offsets[tier + 1] = definitions.len();
        }
        assert!(
            u32::try_from(definitions.len()).is_ok(),
            "too many characters"
        );
        Self {
            garden: None,
            traits: Vec::new(),
            target_rules: Vec::new(),
            definitions,
            s2_roles: None,

            offsets,
        }
    }

    /// 在共享定义表之前登记羁绊。门槛为严格递增的正人数。
    pub fn define_trait(
        &mut self,
        kind: TraitKind,
        thresholds: impl Into<Box<[usize]>>,
    ) -> TraitId {
        let thresholds = thresholds.into();
        assert!(
            thresholds.first().is_none_or(|&n| n > 0) && thresholds.windows(2).all(|w| w[0] < w[1])
        );
        let id = TraitId::from_index(self.traits.len());
        self.traits.push(TraitDefinition {
            s2_id: None,
            kind,
            thresholds,
        });
        id
    }

    pub fn set_target_rule(&mut self, id: TraitId, rule: crate::traits::TargetRule) {
        assert!(id.index() < self.trait_count());
        if let Some(entry) = self.target_rules.iter_mut().find(|entry| entry.0 == id) {
            entry.1 = rule;
        } else {
            self.target_rules.push((id, rule));
        }
    }

    pub(crate) fn target_rule(&self, id: TraitId) -> Option<crate::traits::TargetRule> {
        self.target_rules
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| entry.1)
    }

    pub fn trait_definition(&self, id: TraitId) -> &TraitDefinition {
        &self.traits[id.index()]
    }
    pub fn trait_count(&self) -> usize {
        self.traits.len()
    }

    pub fn set_skill_ids(&mut self, character: CharacterId, ids: impl Into<Box<[u32]>>) {
        self.definitions[character.index()].skill_ids = ids.into();
    }

    pub fn set_innate_traits(&mut self, character: CharacterId, ids: impl Into<Box<[TraitId]>>) {
        let ids = ids.into();
        assert!(
            ids.iter()
                .enumerate()
                .all(|(i, id)| id.index() < self.traits.len() && !ids[..i].contains(id))
        );
        self.definitions[character.index()].innate_traits = ids;
    }

    pub(crate) fn base_tier(&self, id: CharacterId) -> ShopTier {
        ShopTier::new(self.get(id).base_cost).expect("catalog has five initial tiers")
    }

    pub fn character_id(&self, cost: u8, ordinal: usize) -> CharacterId {
        let range = self.tier_range(usize::from(cost - 1));
        assert!(ordinal < range.len(), "character ordinal outside cost tier");
        self.id_at(range.start + ordinal)
    }

    pub(crate) fn id_at(&self, index: usize) -> CharacterId {
        debug_assert!(index < self.definitions.len());
        CharacterId(index as u32)
    }

    pub fn get(&self, id: CharacterId) -> &CharacterDefinition {
        &self.definitions[id.index()]
    }

    pub(crate) fn tier_range(&self, tier: usize) -> std::ops::Range<usize> {
        self.offsets[tier]..self.offsets[tier + 1]
    }
}

#[cfg(test)]
mod skill_tests {
    use super::*;
    #[test]
    fn skills_belong_to_the_character_definition() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 2],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let character = catalog.character_id(1, 0);
        catalog.set_skill_ids(character, [14, 27]);
        assert_eq!(&*catalog.get(character).skill_ids, &[14, 27]);
        assert!(catalog.get(catalog.character_id(1, 1)).skill_ids.is_empty());
    }
}
