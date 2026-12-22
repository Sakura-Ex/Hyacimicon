use super::{Mechanics, Scenario, Unit};

/// 角色在现有队员上安装动作和机制。阵容长度、敌方单位和战斗预算由场景维护。
pub(crate) struct CharacterSetup<'a> {
    pub(crate) allies: &'a mut [Unit],
    pub(crate) mechanics: &'a mut Mechanics,
    pub(super) waves: &'a [Vec<Unit>],
    skill_point_maximum: &'a mut u8,
}

impl Scenario {
    pub(super) fn character_setup(&mut self) -> CharacterSetup<'_> {
        CharacterSetup {
            allies: &mut self.allies,
            mechanics: &mut self.mechanics,
            waves: &self.waves,
            skill_point_maximum: &mut self.ally_skill_points.maximum,
        }
    }
}

impl CharacterSetup<'_> {
    pub(crate) fn participants(&self) -> impl Iterator<Item = (usize, &Unit)> {
        self.mechanics.participants(self.allies)
    }

    pub(crate) fn has_unit_id(&self, id: &str) -> bool {
        self.allies
            .iter()
            .chain(self.waves.iter().flatten())
            .any(|unit| unit.id == id)
    }

    pub(crate) fn max_wave_size(&self) -> usize {
        self.waves.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub(crate) fn increase_skill_point_maximum(&mut self, amount: u8) -> Result<u8, String> {
        *self.skill_point_maximum = self
            .skill_point_maximum
            .checked_add(amount)
            .ok_or("skill point maximum overflow")?;
        Ok(*self.skill_point_maximum)
    }
}
