use crate::{CharacterId, Position, RunState, UnitId};

/// 投影仪的费用和成员限制。实际使用还需检查库存、目标实例与放置位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ProjectorKind {
    /// 实习生投影仪，仅限一费。
    Intern,
    /// 员工投影仪，限三费及以下。
    Employee,
    /// 完美投影仪，允许任意费用。
    Perfect,
    /// 仅复制三费及以下的开拓银轨角色。
    Trailblaze,
    /// 复制任意费用的开拓银轨角色。
    PerfectTrailblaze,
    /// 仅复制一费的开拓银轨角色。
    InternTrailblaze,
}

impl ProjectorKind {
    pub(crate) const ALL: [Self; 6] = [
        Self::Intern,
        Self::Employee,
        Self::Perfect,
        Self::Trailblaze,
        Self::PerfectTrailblaze,
        Self::InternTrailblaze,
    ];

    fn accepts(self, cost: u8) -> bool {
        match self {
            Self::Intern | Self::InternTrailblaze => cost == 1,
            Self::Employee | Self::Trailblaze => cost <= 3,
            Self::Perfect | Self::PerfectTrailblaze => true,
        }
    }

    pub(super) fn placement(
        self,
        run: &RunState,
        target: UnitId,
    ) -> Option<(CharacterId, ProjectorPlacement)> {
        if run.items.projector_uses(self) == 0
            || !run.units.contains(target)
            || run.is_summoned(target)
        {
            return None;
        }
        let character = run.unit(target).character;
        let definition = run.catalog.get(character);
        if !self.accepts(run.character_cost(character))
            || (matches!(
                self,
                Self::Trailblaze | Self::PerfectTrailblaze | Self::InternTrailblaze
            ) && !run.battle_trait_ids(character).contains(&100502))
        {
            return None;
        }
        if run.traits.moon_lord_body(character).is_some() {
            return Some((character, ProjectorPlacement::MoonLord));
        }
        let placement = if let Some(slot) = run.board.bench().iter().position(Option::is_none) {
            ProjectorPlacement::Bench(slot)
        } else {
            if definition.max_stars < 2 {
                return None;
            }
            let mut copies = run.positioned_copies(character, 1);
            ProjectorPlacement::Promote {
                survivor: copies.next()?,
                material: copies.next()?,
            }
        };
        Some((character, placement))
    }
}

pub(super) enum ProjectorPlacement {
    MoonLord,
    Bench(usize),
    Promote {
        survivor: (Position, UnitId),
        material: (Position, UnitId),
    },
}

impl super::Items {
    pub(crate) fn clear_employee_projectors(&mut self) {
        self.projector_uses[ProjectorKind::Employee as usize] = 0;
    }

    /// 返回该类投影仪当前可用次数。检查特定目标请用 [`crate::RunState::can_use_projector`]。
    pub fn projector_uses(&self, kind: ProjectorKind) -> u32 {
        self.projector_uses[kind as usize]
    }

    pub(crate) fn projectors(&self) -> [(ProjectorKind, u32); ProjectorKind::ALL.len()] {
        ProjectorKind::ALL.map(|kind| (kind, self.projector_uses(kind)))
    }

    pub(super) fn spend_projector(&mut self, kind: ProjectorKind) {
        let count = &mut self.projector_uses[kind as usize];
        *count = count.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests;
