//! 身份与施放对象在场景内解析，不依赖角色目录。
use super::*;

pub(super) fn support_target(effect: &Effect) -> Option<Target> {
    match effect {
        Effect::TeamShield { .. } => Some(Target::AllAllies),
        Effect::Heal { target, .. }
        | Effect::DynamicHeal { target, .. }
        | Effect::HealBy { target, .. }
        | Effect::Shield { target, .. }
        | Effect::LayeredShield { target, .. }
        | Effect::Dispel { target, .. }
        | Effect::DispelLatest { target, .. }
        | Effect::DispelMatching { target, .. }
        | Effect::DispelWith { target, .. }
        | Effect::Energy { target, .. }
        | Effect::DynamicEnergy { target, .. }
        | Effect::TaggedEnergy { target, .. }
        | Effect::RegenerateEnergy { target, .. }
        | Effect::UltimateResource { target, .. }
        | Effect::ActivateUltimate { target }
        | Effect::FillUltimate { target }
        | Effect::Speed { target, .. }
        | Effect::MakeTargetReady { target }
        | Effect::SetActionDistance { target, .. }
        | Effect::Advance { target, .. }
        | Effect::AdvanceAxes { target, .. }
        | Effect::AdvanceWithSummons { target, .. }
        | Effect::AdvanceByTurn { target, .. }
        | Effect::SetNextTurnDistance { target, .. }
        | Effect::AdvanceNext { target, .. } => Some(*target),
        _ => effect.added_modifier_target(),
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn profile(&self, unit: UnitId) -> Option<&BattleProfile> {
        let all = &self.rules().battle_profiles;
        all.get(&self.rule_id(unit))
            .or_else(|| all.get(&self.owner_id(unit)))
    }
    pub(in crate::engine) fn profile_element(&self, unit: UnitId) -> Result<Element, String> {
        self.profile(unit)
            .or_else(|| self.memosprite_owner(unit).and_then(|i| self.profile(i)))
            .map(|p| p.element)
            .ok_or_else(|| format!("missing battle profile for unit {}", self.owner_id(unit)))
    }
    pub(in crate::engine) fn path_count(&self, unit: UnitId, path: BattlePath) -> usize {
        if !self.units[unit].ally {
            return 0;
        }
        let profiles = &self.rules().battle_profiles;
        self.input
            .participants()
            .filter(|(_, u)| profiles.get(&u.id).and_then(|p| p.path) == Some(path))
            .count()
    }
    pub(in crate::engine) fn current_action_identity(&self) -> f64 {
        self.current_action
            .map_or(0., |a| f64::from(a.profile.identity))
    }

    pub(in crate::engine) fn current_enhanced_basic(&self) -> bool {
        self.current_action
            .is_some_and(|a| a.profile.enhanced_basic)
    }

    pub(in crate::engine) fn current_audience(&self) -> Option<SkillAudience> {
        let a = self.current_action?;
        let same_side = |i: UnitId| self.units[i].ally == self.units[a.actor].ally;
        Some(match a.profile.audience {
            Audience::BoundOr(_) if self.bound_target.is_some_and(same_side) => {
                SkillAudience::SingleAlly
            }
            Audience::Fixed(value) | Audience::BoundOr(value) => value,
        })
    }
}

#[derive(Clone, Copy)]
pub(in crate::engine) struct ActionProfile {
    identity: u32,
    audience: Audience,
    enhanced_basic: bool,
}

#[derive(Clone, Copy)]
enum Audience {
    Fixed(SkillAudience),
    /// 分段施放时主目标可能变化，查询时再判断阵营。
    BoundOr(SkillAudience),
}

impl ActionProfile {
    fn unbound(action: &Action, profile: Option<&BattleProfile>, identity: u32) -> Self {
        let audience = profile.and_then(|p| p.audiences.get(&action.id)).copied();
        Self::bind(action, profile, audience, identity)
    }

    pub(in crate::engine) fn bind(
        action: &Action,
        profile: Option<&BattleProfile>,
        audience: Option<SkillAudience>,
        identity: u32,
    ) -> Self {
        let audience = audience.map_or_else(|| Audience::infer(&action.effects), Audience::Fixed);
        Self {
            identity,
            audience,
            enhanced_basic: action.kind == ActionKind::Basic
                && profile.is_some_and(|p| p.enhanced_basics.contains(&action.id)),
        }
    }
}

impl Audience {
    fn infer(effects: &[Effect]) -> Self {
        let mut team = false;
        let mut fallback = SkillAudience::Opponent;
        for effect in effects {
            if targets::direct_attack_target(effect).is_some()
                || matches!(
                    effect,
                    Effect::AttackInstance { .. }
                        | Effect::AttackSegment { .. }
                        | Effect::DynamicBounce { .. }
                        | Effect::PreselectedVolley { .. }
                )
            {
                return Self::Fixed(SkillAudience::Opponent);
            }
            // 团队支援覆盖自身效果，后续若有直接攻击仍以攻击为准。
            if let Effect::WithTargets { selection, .. }
            | Effect::WithFilteredTargets { selection, .. } = effect
            {
                team |= selection.side == TargetSide::Friendly
                    && selection.count.is_none()
                    && matches!(
                        selection.area,
                        TargetArea::All
                            | TargetArea::AllIncludingUnselectable
                            | TargetArea::AllIncludingPendingDeath { .. }
                    );
            } else {
                match support_target(effect) {
                    Some(
                        Target::AllAllies | Target::TeamAuraRecipients | Target::ParticipantRoster,
                    ) => team = true,
                    Some(Target::SelfUnit) => fallback = SkillAudience::Caster,
                    _ => {}
                }
            }
        }
        if team {
            Self::Fixed(SkillAudience::Team)
        } else {
            Self::BoundOr(fallback)
        }
    }
}

/// 没有普通动作槽的传统召唤物和心控动作，在建场时绑定事件名和动作分类。
#[derive(Default)]
pub(in crate::engine) struct ActionProfiles {
    controls: std::collections::BTreeMap<String, (Vec<ActionProfile>, Option<EventNameId>)>,
    summons: Vec<SummonProfile>,
}
struct SummonProfile {
    owner: UnitId,
    original: ActionProfile,
    transformed: ActionProfile,
    event_name: Option<EventNameId>,
}

impl ActionProfiles {
    pub(in crate::engine) fn bind(
        units: &[state::CombatUnit<'_>],
        rules: &Mechanics,
        events: &EventNames<'_>,
        mut ids: std::ops::RangeFrom<u32>,
    ) -> Self {
        let mut result = Self::default();
        for action in rules
            .control_actions
            .values()
            .chain(rules.mind_control.iter().map(|c| &c.action))
        {
            let profiles = units
                .iter()
                .map(|unit| {
                    let profile = rules.battle_profiles.get(&unit.spec.rule_id);
                    ActionProfile::unbound(action, profile, ids.next().unwrap())
                })
                .collect();
            result
                .controls
                .insert(action.id.clone(), (profiles, events.lookup(&action.id)));
        }
        // 受控召唤物会在变身时移交给实体，实体没有独立资料时沿用主人资料。
        for summon in &rules.traditional_summons {
            let owner = summon.owner;
            let action = &summon.action;
            let identity = ids.next().unwrap();
            let original =
                ActionProfile::unbound(action, rules.battle_profiles.get(&owner), identity);
            let transformed = rules
                .transformations
                .get(&owner)
                .and_then(|form| rules.battle_profiles.get(&form.entity_id))
                .map_or(original, |profile| {
                    ActionProfile::unbound(action, Some(profile), identity)
                });
            result.summons.push(SummonProfile {
                owner,
                original,
                transformed,
                event_name: events.lookup(&action.id),
            });
        }
        result
    }
}
impl<F: DamageFormula> State<'_, F> {
    pub(super) fn resolve_profile(
        &self,
        actor: UnitId,
        action: &Action,
        source: CastSource,
    ) -> (ActionProfile, Option<EventNameId>) {
        let unit = &self.units[actor];
        match source {
            CastSource::Slot(id) => {
                let selected = self.selection(actor, id);
                (selected.profile, selected.event_name)
            }
            CastSource::Summon(id) => {
                let binding = &self.action_profiles.summons[self.summons[id.0].declaration];
                let profile = if binding.owner == unit.spec.rule_id {
                    binding.original
                } else {
                    binding.transformed
                };
                (profile, binding.event_name)
            }
            CastSource::Controlled => {
                let (profiles, name) = &self.action_profiles.controls[&action.id];
                (profiles[unit.spec.rule_id.index()], *name)
            }
        }
    }
}
