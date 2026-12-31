//! 4.8 GridFightTraitLayer。光环羁绊单独计档，从师只借用效果。
use super::catalog::Rule;
use crate::traits::{Contribution, SAVIOR};
use crate::{EffectHandle, MemberTarget, RunState, TraitKind, UnitId};

impl Rule {
    fn contribution(self) -> Contribution {
        match self {
            Self::Savior => Contribution::Savior,
            Self::Destiny => Contribution::DoubleEmblems,
            _ => Contribution::Normal,
        }
    }

    fn bond(self) -> Option<u32> {
        match self {
            Rule::JointFollowUp => Some(400102),
            Rule::FourD => Some(400202),
            Rule::StarOath => Some(400302),
            Rule::Savior => Some(SAVIOR),
            Rule::Apprentice => Some(400502),
            _ => None,
        }
    }
}

impl RunState {
    pub(super) fn sync_spotlight_membership(&mut self, handle: EffectHandle, active: bool) {
        let Some((MemberTarget::Character(ch), rule)) = self
            .owned_spotlights()
            .find(|r| r.handle == handle)
            .map(|r| (r.target, r.rule()))
        else {
            return;
        };
        self.change_contribution(ch, rule.contribution(), active);
        if let Some(id) = rule.bond().and_then(|n| self.catalog.s2_trait(n)) {
            if active {
                self.grant_member_trait(ch, id, Some(handle));
            } else {
                self.revoke_member_trait(ch, id, Some(handle));
            }
        }
        if active
            && rule == Rule::Savior
            && let Some(unit) = self.field_holder(MemberTarget::Character(ch))
        {
            self.return_incompatible_equipment(unit, ch);
        }
    }

    // 试算移除唱名额外槽会恢复的原贡献和共生战衣，不改动绑定、装备或计数。
    pub(crate) fn contribution_before_calling(
        &self,
    ) -> Option<(crate::CharacterId, Contribution, bool)> {
        use crate::EffectStatus::{Active, Expired, Suspended};

        let moon = self.moon_spotlight()?;
        // 同名的召唤腾荒不持有普通角色绑定的光环。
        let ch = self.field_character(moon.target)?;
        // 闭关到期或手动暂停仍占着原槽位，继续覆盖早先选中的光环。
        if !matches!(
            self.effect_status(moon.handle),
            Some(Active | Expired | Suspended)
        ) {
            return None;
        }
        let previous = self
            .owned_spotlights()
            .filter(|r| r.target == moon.target && r.handle != moon.handle)
            .last()
            .filter(|r| self.active_if_uncovered(r.handle));
        Some((
            ch,
            previous.map_or(Contribution::Normal, |r| r.rule().contribution()),
            previous.is_some_and(|r| r.rule() == Rule::Suit),
        ))
    }

    pub(crate) fn trait_contribution(&self, ch: crate::CharacterId) -> Contribution {
        if self
            .twin_dragons()
            .is_some_and(|(_, back)| self.unit(back).character == ch)
        {
            return Contribution::Summoned;
        }
        self.active_lights()
            .find(|r| r.target == MemberTarget::Character(ch))
            .map_or(Contribution::Normal, |r| r.rule().contribution())
    }

    pub(super) fn spotlight_tier(&self, rule: Rule) -> usize {
        rule.bond()
            .and_then(|n| self.catalog.s2_trait(n))
            .map_or(1, |id| self.trait_status(id).active_threshold)
    }

    pub(super) fn can_follow_up(&self, id: UnitId) -> bool {
        self.battle_trait_ids(self.unit(id).character)
            .contains(&200102)
    }

    pub(crate) fn choose_mentor(&mut self, student: UnitId, mentor: UnitId) -> bool {
        if !self.field().contains(&Some(student))
            || !self.field().contains(&Some(mentor))
            || self.is_summoned(student)
            || self.is_summoned(mentor)
        {
            return false;
        }
        let learner = self.unit(student).character;
        let teacher = self.unit(mentor).character;
        if learner == teacher {
            return false;
        }
        let Some(i) = self.current_indices().find(|&i| {
            let r = &self.spotlight_history()[i];
            r.rule() == Rule::Apprentice
                && r.target.matches(student, self)
                && self.effect_active(r.handle)
        }) else {
            return false;
        };
        self.spotlights.as_mut().unwrap().history[i].mentor = Some(teacher);
        true
    }

    /// 返回当前生效的师父实例。同名角色重新上场时恢复。
    pub fn spotlight_mentor(&self, student: UnitId) -> Option<UnitId> {
        if !self.field().contains(&Some(student)) {
            return None;
        }
        self.bound_mentor(self.holder_spotlight(student)?)
    }

    fn bound_mentor(&self, record: &super::SpotlightRecord) -> Option<UnitId> {
        self.field_holder(MemberTarget::Character(record.mentor?))
    }

    /// 师父已经激活的非独立羁绊。徒弟享受效果，羁绊人数保持原值。
    pub fn mentor_traits(&self, student: UnitId) -> Vec<u32> {
        let Some(teacher) = self.spotlight_mentor(student) else {
            return Vec::new();
        };
        self.borrow_active_traits([teacher])
    }

    /// 从师借用师父的羁绊，救世主借用前台所有已激活的非独立羁绊。
    /// 按成员和羁绊顺序去重，不增加羁绊人数，也不转借已经借来的效果。
    pub fn borrowed_traits(&self, unit: UnitId) -> Vec<u32> {
        if !self.field().contains(&Some(unit)) || self.is_summoned(unit) {
            return Vec::new();
        }
        self.holder_spotlight(unit)
            .map_or_else(Vec::new, |r| self.borrowed_spotlight_traits(r))
    }

    // 签发时已核对上场实例和光环归属，复用当前记录。
    pub(crate) fn borrowed_spotlight_traits(&self, record: &super::SpotlightRecord) -> Vec<u32> {
        match record.rule() {
            Rule::Savior => self.borrow_active_traits(self.front().iter().flatten().copied()),
            Rule::Apprentice => self.borrow_active_traits(self.bound_mentor(record)),
            _ => Vec::new(),
        }
    }

    fn borrow_active_traits(&self, sources: impl IntoIterator<Item = UnitId>) -> Vec<u32> {
        let mut ids = Vec::new();
        for source in sources {
            for n in self.battle_trait_ids(self.unit(source).character) {
                if !ids.contains(&n)
                    && self.catalog.s2_trait(n).is_some_and(|id| {
                        matches!(
                            self.catalog.trait_definition(id).kind,
                            TraitKind::Style | TraitKind::Faction
                        ) && self.trait_status(id).active_threshold > 0
                    })
                {
                    ids.push(n);
                }
            }
        }
        ids
    }
}
