//! 身份与施放对象在场景内解析，不依赖角色目录。
use super::*;

pub(super) fn support_target(effect: &Effect) -> Option<Target> {
    match effect {
        Effect::Heal { target, .. }
        | Effect::DynamicHeal { target, .. }
        | Effect::HealBy { target, .. }
        | Effect::Shield { target, .. }
        | Effect::LayeredShield { target, .. }
        | Effect::AddModifier { target, .. }
        | Effect::Dispel { target, .. }
        | Effect::DispelLatest { target, .. }
        | Effect::Energy { target, .. }
        | Effect::DynamicEnergy { target, .. }
        | Effect::RegenerateEnergy { target, .. }
        | Effect::UltimateResource { target, .. }
        | Effect::ActivateUltimate { target }
        | Effect::Speed { target, .. }
        | Effect::MakeTargetReady { target }
        | Effect::Advance { target, .. }
        | Effect::AdvanceAxes { target, .. }
        | Effect::AdvanceWithSummons { target, .. }
        | Effect::AdvanceByTurn { target, .. }
        | Effect::AdvanceNext { target, .. } => Some(*target),
        _ => None,
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn profile(&self, unit: UnitId) -> Option<&BattleProfile> {
        let all = &self.input.mechanics.battle_profiles;
        all.get(&self.units[unit.index()].spec.rule_id)
            .or_else(|| all.get(&self.owner_id(unit)))
    }
    pub(in crate::engine) fn profile_element(&self, unit: UnitId) -> Result<Element, String> {
        self.profile(unit)
            .or_else(|| self.memosprite_owner(unit).and_then(|i| self.profile(i)))
            .map(|p| p.element)
            .ok_or_else(|| format!("missing battle profile for unit {}", self.owner_id(unit)))
    }
    pub(in crate::engine) fn path_count(&self, unit: UnitId, path: BattlePath) -> usize {
        if !self.units[unit.index()].ally {
            return 0;
        }
        self.input
            .participants()
            .filter(|(_, u)| {
                self.input
                    .mechanics
                    .battle_profiles
                    .get(&u.id)
                    .and_then(|p| p.path)
                    == Some(path)
            })
            .count()
    }
    pub(in crate::engine) fn current_action_slot(&self) -> f64 {
        self.current_action
            .and_then(|a| a.slot)
            .map_or(0., |slot| (slot.0 + 1) as f64)
    }
    pub(in crate::engine) fn current_enhanced_basic(&self) -> bool {
        self.current_action.is_some_and(|a| {
            a.kind == ActionKind::Basic
                && self
                    .profile(a.actor)
                    .is_some_and(|p| p.enhanced_basics.contains(&a.definition.id))
        })
    }

    /// 优先使用场景声明，再查已绑定的单体目标和队伍支援动作。攻击的附带治疗不改变主要目标。
    pub(in crate::engine) fn current_audience(&self) -> Option<SkillAudience> {
        let a = self.current_action?;
        if let Some(explicit) = self
            .profile(a.actor)
            .and_then(|p| p.audiences.get(&a.definition.id))
        {
            return Some(*explicit);
        }
        if a.slot.is_some_and(|id| self.targets_allies(a.actor, id)) {
            return Some(SkillAudience::SingleAlly);
        }
        let effects = &a.definition.effects;
        if effects.iter().any(|e| {
            targets::direct_attack_target(e).is_some()
                || matches!(
                    e,
                    Effect::AttackInstance { .. }
                        | Effect::AttackSegment { .. }
                        | Effect::DynamicBounce { .. }
                        | Effect::PreselectedVolley { .. }
                )
        }) {
            return Some(SkillAudience::Opponent);
        }
        if effects.iter().any(|e| {
            matches!(
                support_target(e),
                Some(Target::AllAllies | Target::TeamAuraRecipients | Target::ParticipantRoster)
            ) || matches!(
                e,
                Effect::WithTargets {
                    selection: TargetSelection {
                        side: TargetSide::Friendly,
                        area: TargetArea::All | TargetArea::AllIncludingUnselectable,
                        count: None,
                        ..
                    },
                    ..
                }
            )
        }) {
            return Some(SkillAudience::Team);
        }
        if self
            .bound_target
            .is_some_and(|i| self.units[i.index()].ally == self.units[a.actor.index()].ally)
        {
            return Some(SkillAudience::SingleAlly);
        }
        if effects
            .iter()
            .any(|e| support_target(e) == Some(Target::SelfUnit))
        {
            return Some(SkillAudience::Caster);
        }
        Some(SkillAudience::Opponent)
    }
}
