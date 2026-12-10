/// 由角色定义表签发的角色定义 ID，适用于采用同一角色排列的局面。
///
/// ```compile_fail
/// use run_core::CharacterId;
/// let id = CharacterId(42);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug)]
pub struct CharacterDefinition {
    pub base_cost: u8,
    pub max_stars: u8,
}

#[derive(Debug)]
pub struct CharacterCatalog {
    definitions: Vec<CharacterDefinition>,
    offsets: [usize; 6],
}

impl CharacterCatalog {
    pub fn new(groups: [Vec<CharacterSpec>; 5]) -> Self {
        let mut definitions = Vec::with_capacity(groups.iter().map(Vec::len).sum());
        let mut offsets = [0; 6];
        for (tier, group) in groups.into_iter().enumerate() {
            for spec in group {
                assert!(spec.max_stars > 0, "max_stars must be positive");
                definitions.push(CharacterDefinition {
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
            definitions,
            offsets,
        }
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
