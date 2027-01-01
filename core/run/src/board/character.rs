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
    /// 常规合成可达到的最高星级，必须大于零。
    pub max_stars: u8,
}

/// 角色原卡的固定数据。实际费用和战斗形态通过 [`crate::RunState::character_form`] 读取。
#[derive(Clone, Debug)]
pub struct CharacterDefinition {
    /// 该角色定义关联的技能编号，按登记顺序保存。
    pub skill_ids: Box<[u32]>,
    /// 固有羁绊在同一目录中的编号，按登记顺序排列。
    pub innate_traits: Box<[TraitId]>,
    /// 初始费用，取决于建目录时所在的一至五费组。
    pub base_cost: u8,
    /// 常规合成上限。赛季特殊升星另行校验。
    pub max_stars: u8,
}

/// 一局共用的角色与羁绊定义表。先按费用组建表，再登记羁绊、技能和赛季编号，最后交给牌库或局面。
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
    /// 传入依次对应一至五费的五组定义，组内顺序决定 [`Self::character_id`] 的序号。允许空组。
    ///
    /// # Panics
    /// 有角色的星级上限为零，或角色总数超出 `u32` 时触发。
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

    /// 绑定或替换指定羁绊的目标选择规则。羁绊编号必须由此目录签发，越界会触发 panic。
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

    /// 按本目录的羁绊编号读取门槛与类别。编号越界会触发 panic。
    pub fn trait_definition(&self, id: TraitId) -> &TraitDefinition {
        &self.traits[id.index()]
    }
    /// 返回已登记羁绊的数量，供验证零基下标。
    pub fn trait_count(&self) -> usize {
        self.traits.len()
    }

    /// 整批替换该角色的技能编号，保留输入顺序。角色编号越界会触发 panic。
    pub fn set_skill_ids(&mut self, character: CharacterId, ids: impl Into<Box<[u32]>>) {
        self.definitions[character.index()].skill_ids = ids.into();
    }

    /// 整批替换角色的固有羁绊。角色或羁绊编号越界、同一羁绊出现两次都会触发 panic。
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

    /// 按一至五费和组内零基序号取得定义编号。费用或序号超出建表时的范围会触发 panic。
    pub fn character_id(&self, cost: u8, ordinal: usize) -> CharacterId {
        let range = self.tier_range(usize::from(cost - 1));
        assert!(ordinal < range.len(), "character ordinal outside cost tier");
        self.id_at(range.start + ordinal)
    }

    pub(crate) fn id_at(&self, index: usize) -> CharacterId {
        debug_assert!(index < self.definitions.len());
        CharacterId(index as u32)
    }

    /// 读取本目录签发的角色定义。编号越界会触发 panic。
    pub fn get(&self, id: CharacterId) -> &CharacterDefinition {
        &self.definitions[id.index()]
    }

    pub(crate) fn tier_range(&self, tier: usize) -> std::ops::Range<usize> {
        self.offsets[tier]..self.offsets[tier + 1]
    }
}

#[cfg(test)]
mod skill_tests;
