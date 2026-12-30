//! 身份与施放对象在场景内解析，不依赖角色目录。
use super::*;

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
        let same_side = |i: UnitId| self.units[i].ally == self.units[a.actor()].ally;
        Some(match a.profile.audience {
            Audience::BoundOr(_) if self.bound_target().is_some_and(same_side) => {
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
    /// 选区或旧名单指定的中心阵营。资料覆盖施放对象时保留选人规则。
    pub(in crate::engine) friendly_primary: bool,
    enhanced_basic: bool,
}

#[derive(Clone, Copy)]
enum Audience {
    Fixed(SkillAudience),
    /// 分段施放时主目标可能变化，查询时再判断阵营。
    BoundOr(SkillAudience),
}

impl ActionProfile {
    /// 受控动作可由多名单位共用。每招只分析一次，单位资料仍可覆盖默认分类。
    fn unbound(
        action: &Action,
    ) -> Result<impl Fn(Option<&BattleProfile>, u32) -> Self + '_, String> {
        let center = ActionTargets::analyze(&action.effects)
            .primary_side()
            .map_err(|reason| format!("{reason} {}", action.id))?;
        let friendly = center == Some(TargetSide::Friendly);
        let inferred = if friendly {
            Audience::Fixed(SkillAudience::SingleAlly)
        } else {
            Audience::infer(&action.effects)
        };
        Ok(move |profile: Option<&BattleProfile>, identity| {
            let audience = profile
                .and_then(|p| p.audiences.get(&action.id))
                .copied()
                .map_or(inferred, Audience::Fixed);
            Self::new(action, profile, audience, friendly, identity)
        })
    }

    pub(in crate::engine) fn bind(
        action: &Action,
        profile: Option<&BattleProfile>,
        audience: Option<SkillAudience>,
        friendly: bool,
        identity: u32,
    ) -> Self {
        let audience = audience.map_or_else(|| Audience::infer(&action.effects), Audience::Fixed);
        Self::new(action, profile, audience, friendly, identity)
    }
    fn new(
        action: &Action,
        profile: Option<&BattleProfile>,
        audience: Audience,
        friendly_primary: bool,
        identity: u32,
    ) -> Self {
        Self {
            identity,
            audience,
            friendly_primary,
            enhanced_basic: action.kind == ActionKind::Basic
                && profile.is_some_and(|p| p.enhanced_basics.contains(&action.id)),
        }
    }
}

impl Audience {
    fn infer(effects: &[Effect]) -> Self {
        let mut team = false;
        let mut fallback = SkillAudience::Opponent;
        for node in effects.iter().map(Effect::semantics) {
            if node.direct_attack_target().is_some()
                || matches!(
                    node,
                    EffectSemantics::Instance(_)
                        | EffectSemantics::Segment(_)
                        | EffectSemantics::Bounce(..)
                        | EffectSemantics::Volley { .. }
                )
            {
                return Self::Fixed(SkillAudience::Opponent);
            }
            // 团队支援覆盖自身效果，后续若有直接攻击仍以攻击为准。
            if let EffectSemantics::Selection { selection, .. } = node {
                match (selection.side, selection.pattern()) {
                    (TargetSide::Opposing, Some(_)) => return Self::Fixed(SkillAudience::Opponent),
                    (TargetSide::Friendly, Some(TargetPattern::All)) => team = true,
                    _ => {}
                }
            } else {
                match node.support_target() {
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
pub(in crate::engine) struct ActionProfiles<'a> {
    controls: std::collections::HashMap<declarations::Declaration<'a, Action>, ControlledProfile>,
    summons: Vec<SummonProfile>,
}
type ControlledProfile = (Vec<ActionProfile>, Option<EventNameId>);
struct SummonProfile {
    owner: UnitId,
    original: ActionProfile,
    transformed: ActionProfile,
    event_name: Option<EventNameId>,
}

impl<'a> ActionProfiles<'a> {
    pub(in crate::engine) fn bind(
        units: &[state::CombatUnit<'_>],
        rules: &'a Mechanics,
        events: &EventNames<'_>,
        mut ids: std::ops::RangeFrom<u32>,
    ) -> Result<Self, String> {
        let mut result = Self::default();
        for action in rules
            .control_actions
            .values()
            .chain(rules.mind_control.iter().map(|c| &c.action))
        {
            let bind = ActionProfile::unbound(action)?;
            let profiles = units
                .iter()
                .map(|unit| {
                    let profile = rules.battle_profiles.get(&unit.spec.rule_id);
                    bind(profile, ids.next().unwrap())
                })
                .collect();
            result.controls.insert(
                declarations::Declaration(action),
                (profiles, events.lookup(&action.id)),
            );
        }
        // 受控召唤物会在变身时移交给实体，实体没有独立资料时沿用主人资料。
        for summon in &rules.traditional_summons {
            let owner = summon.owner;
            let action = &summon.action;
            let identity = ids.next().unwrap();
            let bind = ActionProfile::unbound(action)?;
            let original = bind(rules.battle_profiles.get(&owner), identity);
            let transformed = rules
                .transformations
                .get(&owner)
                .and_then(|form| rules.battle_profiles.get(&form.entity_id))
                .map_or(original, |profile| bind(Some(profile), identity));
            result.summons.push(SummonProfile {
                owner,
                original,
                transformed,
                event_name: events.lookup(&action.id),
            });
        }
        Ok(result)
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
            CastSource::Summon(cast) => {
                let binding = &self.action_profiles.summons[self.summons[cast.id().0].declaration];
                let profile = if binding.owner == unit.spec.rule_id {
                    binding.original
                } else {
                    binding.transformed
                };
                (profile, binding.event_name)
            }
            CastSource::Controlled => {
                let (profiles, name) =
                    &self.action_profiles.controls[&declarations::Declaration(action)];
                (profiles[unit.spec.rule_id.index()], *name)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_named_control_actions_keep_separate_profiles() {
        let mut rules = Mechanics::default();
        for status in ["left", "right"] {
            rules
                .control_actions
                .insert(status.into(), Action::insert_effects("shared", vec![]));
        }
        let mut names = EventNames::default();
        for action in rules.control_actions.values() {
            names.bind(&action.id);
        }
        let profiles = ActionProfiles::bind(&[], &rules, &names, 1..).unwrap();
        let keys = |status: &str| declarations::Declaration(&rules.control_actions[status]);
        assert_eq!(profiles.controls.len(), 2);
        assert_eq!(
            profiles.controls[&keys("left")].1,
            profiles.controls[&keys("right")].1
        );
    }

    fn selection(side: TargetSide, pattern: TargetPattern) -> Effect {
        Effect::WithTargets {
            selection: pattern.selection(side),
            effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::ContextTarget,
            }],
        }
    }
    #[test]
    fn friendly_primary_and_blast_use_the_selected_ally_as_audience() {
        for pattern in [TargetPattern::Single, TargetPattern::Blast] {
            let action = Action::insert_effects(
                "friend",
                vec![Effect::Conditional {
                    condition: Condition::HasLivingEnemy,
                    then_effects: vec![selection(TargetSide::Friendly, pattern)],
                    else_effects: vec![],
                }],
            );
            let bind = ActionProfile::unbound(&action).unwrap();
            assert!(matches!(
                bind(None, 1).audience,
                Audience::Fixed(SkillAudience::SingleAlly)
            ));
        }
        assert!(matches!(
            Audience::infer(&[selection(TargetSide::Friendly, TargetPattern::All)]),
            Audience::Fixed(SkillAudience::Team)
        ));
    }
    #[test]
    fn an_opposing_selection_keeps_its_audience_with_team_support() {
        for pattern in [
            TargetPattern::Single,
            TargetPattern::Blast,
            TargetPattern::All,
        ] {
            let effects = [
                selection(TargetSide::Friendly, TargetPattern::All),
                pattern.with_effects(
                    TargetSide::Opposing,
                    vec![Effect::FixedDamage {
                        target: Target::ContextTarget,
                    }],
                ),
            ];
            assert!(matches!(
                Audience::infer(&effects),
                Audience::Fixed(SkillAudience::Opponent)
            ));
        }
    }
    #[test]
    fn team_support_outweighs_self_but_a_direct_attack_takes_precedence() {
        let mut effects = vec![
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
            selection(TargetSide::Friendly, TargetPattern::All),
        ];
        assert!(matches!(
            Audience::infer(&effects),
            Audience::Fixed(SkillAudience::Team)
        ));
        effects.push(Effect::FixedDamage {
            target: Target::AllEnemies,
        });
        assert!(matches!(
            Audience::infer(&effects),
            Audience::Fixed(SkillAudience::Opponent)
        ));
    }
}
