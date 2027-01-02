use crate::{CharacterId, RunState, UnitId, traits::TraitId};

// GridFightTraitBasicInfo，4.8 S2。
pub(crate) const DANCE: u32 = 101002;
pub(crate) const RANGER: u32 = 300302;
const RANGER_OWNER: u32 = 150402;

/// 需要玩家指定角色的羁绊规则。目标按角色定义保留，生效时重新核对当前站位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetRule {
    /// 指定两名不同的上阵角色。梦境交织还要求两人都属于该羁绊。
    DancePartners,
    /// 指定一名前台角色。巡海游侠须排除技能提供者。
    Front,
    /// 为上阵的徒弟指定另一名上阵角色为师父。
    Mentor {
        /// 持有从师效果的徒弟角色定义。
        student: CharacterId,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Selection {
    id: TraitId,
    characters: Vec<CharacterId>,
}

impl Selection {
    pub(super) fn remove(&mut self, character: CharacterId) {
        self.characters.retain(|&id| id != character);
    }
}

impl super::Traits {
    /// 保留仍在场的指定对象，包含暂时失效的目标。
    pub fn targets(&self, id: TraitId) -> &[CharacterId] {
        self.targets
            .iter()
            .find(|entry| entry.id == id)
            .map_or(&[], |entry| &entry.characters)
    }
}

impl RunState {
    fn valid_targets(&self, id: TraitId, targets: &[CharacterId]) -> bool {
        let Some(rule) = self.catalog.target_rule(id) else {
            return false;
        };
        if self.traits.status(id).active_threshold == 0 {
            return false;
        }
        match (rule, targets) {
            (TargetRule::Front, [target]) => {
                self.board
                    .front()
                    .iter()
                    .flatten()
                    .any(|&unit| self.unit(unit).character == *target)
                    && (self.catalog.trait_definition(id).s2_id != Some(RANGER)
                        || self.catalog.s2_role(*target) != Some(RANGER_OWNER))
            }
            (TargetRule::Mentor { student }, [target]) => {
                *target != student
                    && self.character_is_fielded(student)
                    && self.character_is_fielded(*target)
            }
            (TargetRule::DancePartners, [a, b]) => {
                a != b
                    && self.character_is_fielded(*a)
                    && self.character_is_fielded(*b)
                    && (self.catalog.trait_definition(id).s2_id != Some(DANCE)
                        || (self.belongs_to(*a, id) && self.belongs_to(*b, id)))
            }
            _ => false,
        }
    }

    // 操作指定当前实例，持有期按角色保存。同名备战卡不能替场上实例接受指定。
    pub(crate) fn choose_trait_units<const N: usize>(
        &mut self,
        number: u32,
        units: [UnitId; N],
    ) -> bool {
        let Some(id) = self.catalog.s2_trait(number) else {
            return false;
        };
        if !units.iter().all(|u| self.board.field().contains(&Some(*u))) {
            return false;
        }
        let targets = units.map(|unit| self.unit(unit).character);
        self.select_trait_targets(id, &targets)
    }

    /// 按当前上场实例解析已指定且仍满足条件的对象。
    pub(crate) fn active_trait_units<const N: usize>(&self, number: u32) -> Option<[UnitId; N]> {
        let id = self.catalog.s2_trait(number)?;
        let targets: &[CharacterId; N] = self.active_trait_targets(id).try_into().ok()?;
        Some(targets.map(|target| {
            self.board
                .fielded_units()
                .find(|&unit| self.unit(unit).character == target)
                .expect("active targets are on the field")
        }))
    }

    /// 用指定的角色定义替换本项选择。羁绊未激活、人数或站位不符时返回 `false` 并保留旧选择。
    pub fn select_trait_targets(&mut self, id: TraitId, targets: &[CharacterId]) -> bool {
        if !self.valid_targets(id, targets) {
            return false;
        }
        if let Some(selection) = self.traits.targets.iter_mut().find(|entry| entry.id == id) {
            selection.characters.clear();
            selection.characters.extend_from_slice(targets);
        } else {
            self.traits.targets.push(Selection {
                id,
                characters: targets.to_vec(),
            });
        }
        true
    }

    /// 按当前阵容重新检查已指定的全部目标。条件暂时失效时返回空切片，保留的选择可从 [`crate::traits::Traits::targets`] 查看。
    pub fn active_trait_targets(&self, id: TraitId) -> &[CharacterId] {
        let targets = self.traits.targets(id);
        if self.valid_targets(id, targets) {
            targets
        } else {
            &[]
        }
    }
}

#[cfg(test)]
mod tests;
