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
        | Effect::AddModifier { target, .. }
        | Effect::Dispel { target, .. }
        | Effect::DispelLatest { target, .. }
        | Effect::Energy { target, .. }
        | Effect::DynamicEnergy { target, .. }
        | Effect::RegenerateEnergy { target, .. }
        | Effect::UltimateResource { target, .. }
        | Effect::ActivateUltimate { target }
        | Effect::FillUltimate { target }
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
        Some(match a.profile.audience {
            Audience::Fixed(value) => value,
            Audience::BoundOr(fallback) => {
                if self
                    .bound_target
                    .is_some_and(|i| self.units[i.index()].ally == self.units[a.actor.index()].ally)
                {
                    SkillAudience::SingleAlly
                } else {
                    fallback
                }
            }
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
            return Self::Fixed(SkillAudience::Opponent);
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
            return Self::Fixed(SkillAudience::Team);
        }
        Self::BoundOr(
            if effects
                .iter()
                .any(|e| support_target(e) == Some(Target::SelfUnit))
            {
                SkillAudience::Caster
            } else {
                SkillAudience::Opponent
            },
        )
    }
}

/// 没有普通动作槽的传统召唤物和心控动作，在建场时绑定事件名和动作分类。
#[derive(Default)]
pub(in crate::engine) struct ActionProfiles {
    controls: std::collections::BTreeMap<String, Vec<(ActionProfile, Option<EventNameId>)>>,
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
            let event_name = events.lookup(&action.id);
            result.controls.insert(
                action.id.clone(),
                units
                    .iter()
                    .map(|unit| {
                        (
                            ActionProfile::unbound(
                                action,
                                rules.battle_profiles.get(&unit.spec.rule_id),
                                ids.next().unwrap(),
                            ),
                            event_name,
                        )
                    })
                    .collect(),
            );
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
        let unit = &self.units[actor.index()];
        match source {
            CastSource::Slot(id) => {
                let selected = &unit.spec.actions.choices.selections[id.0];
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
                self.action_profiles.controls[&action.id][unit.spec.rule_id.index()]
            }
        }
    }
}
