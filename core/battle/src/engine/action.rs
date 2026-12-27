//! 技能定义、决策槽位与事件来源名称的绑定。
use super::{modifier_index::ModifierIndex, ModifierId};
use super::{Action, ActionKind, BreathSequence, ChargeSequence, ComboSequence, Effect, Mechanics};
use super::{AllyActionRule, AllyPreference, DesignationRules, EnemyScore};
use crate::model::{AutoBlastAttack, AutoHeal, AutoMarkedAttack, BlastScoring, Condition, UnitId};
use std::{collections::HashMap, sync::Arc};

use super::declarations::{Declaration, Requests};
use super::operations::EnemyTargets;
use crate::entries::Entries;

type Names<'a> = HashMap<&'a str, Entries<ActionId>>;

/// 当前执行者动作表中的下标。与单位实例或召唤轴一起使用，换阶段时清理旧请求。
/// 沿用切片的索引宽度，外部操作可无损往返。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ActionId(pub(super) usize);

#[derive(Clone, Copy)]
pub(in crate::engine) struct BoundCombo<'a> {
    pub config: &'a ComboSequence,
    pub ultimate: ActionId,
    pub broken: ActionId,
    pub intact: ActionId,
}
#[derive(Clone, Copy)]
pub(in crate::engine) struct BoundCharge<'a> {
    pub config: &'a ChargeSequence,
    pub ultimate: ActionId,
    pub charge: ActionId,
    pub release: ActionId,
}
#[derive(Clone, Copy)]
pub(in crate::engine) struct BoundBreath<'a> {
    pub config: &'a BreathSequence,
    pub breath: ActionId,
    pub claw: ActionId,
    pub finish: ActionId,
}
#[derive(Clone, Copy)]
pub(super) struct Preparation {
    pub max_uses_per_turn: u8,
    pub count_free_sp: bool,
    pub needs_enemy: bool,
}

/// 每个动作槽只读取所属单位的选招规则。
pub(super) struct Selection<'a> {
    pub profile: super::operations::ActionProfile,
    pub ally: Option<&'a AllyActionRule>,
    pub designation: Option<&'a DesignationRules>,
    pub check_points: bool,
    pub priority_attack: bool,
    pub stance_basic: Option<(ModifierId, BlastScoring)>,
    pub stance_skill: Option<BlastScoring>,
    pub friendly: bool,
    pub targets: EnemyTargets,
    pub weights: Option<&'a std::collections::BTreeMap<UnitId, f64>>,
    pub preference: Option<&'a AllyPreference>,
    pub bonuses: Vec<(ModifierId, f64, f64)>,
    pub enemy: Option<&'a EnemyScore>,
    pub enemy_bonuses: &'a [crate::model::AutoTargetBonus],
    pub scoring: Option<BlastScoring>,
    pub strong: bool,
    pub mark: Option<ModifierId>,
    /// 主目标必须持有当前施放者施加的这个状态。
    pub required_enemy_mark: Option<ModifierId>,
    pub heal_attack: Option<BlastScoring>,
    pub request_only: bool,
    pub preparation: Option<Preparation>,
    pub event_name: Option<EventNameId>,
    pub requirement: Option<(ModifierId, bool)>,
    pub skip: Option<(ModifierId, Option<u8>)>,
    pub form_checks: Option<&'a [Condition]>,
    pub enhanced_form_basic: bool,
    pub ability: Option<&'a super::InsertAbilityRule>,
    pub priorities: Vec<&'a super::InsertActionRule>,
    pub ally_status: Option<(ModifierId, u8)>,
    pub auto_target_lock: Option<ModifierId>,
    pub blast: Option<(&'a AutoBlastAttack, BlastScoring, BlastScoring)>,
    pub marked: Option<(&'a AutoMarkedAttack, BlastScoring, ModifierId)>,
    pub heal: Option<&'a AutoHeal>,
}
/// 规则跟随动作表一起替换。同名动作仅在当前表内解析。
#[derive(Default)]
pub(super) struct Choices<'a> {
    requests: HashMap<Declaration<'a>, ActionId>,
    pub combo: Option<BoundCombo<'a>>,
    pub charge: Option<BoundCharge<'a>>,
    pub breath: Option<BoundBreath<'a>>,
    pub auto_profile: Option<&'a crate::model::AutoProfile>,
    pub ultimate_override: Option<(ModifierId, i32)>,
    pub free_skill: Option<ModifierId>,
    pub substitute: Option<ModifierId>,
    pub assist: Option<ActionId>,
    pub enhancement: Option<[ActionId; 2]>,
    pub selections: Vec<Selection<'a>>,
    pub priority: Vec<(ActionId, &'a [Condition])>,
    pub elation: Option<ActionId>,
    pub promoted: Option<ActionId>,
    pub refresh: Vec<ActionId>,
}

/// 以场景声明顺序保存同名候选，调用方按规则取首项或检查唯一性。
#[derive(Clone)]
pub(super) struct ActionTable<'a> {
    pub(super) choices: Arc<Choices<'a>>,
    definitions: &'a [Action],
    names: Option<Arc<Names<'a>>>,
}

impl<'a> ActionTable<'a> {
    pub(super) fn new(definitions: &'a [Action]) -> Self {
        // 只有一个动作时直接比较名称。多个动作共享同一索引，同名槽位保留声明顺序。
        let names = (definitions.len() > 1).then(|| {
            let mut names = Names::with_capacity(definitions.len());
            for (index, action) in definitions.iter().enumerate() {
                names.entry(&action.id).or_default().push(ActionId(index));
            }
            Arc::new(names)
        });
        Self {
            choices: Arc::default(),
            definitions,
            names,
        }
    }

    pub(super) fn bind(
        &mut self,
        owner: UnitId,
        m: &'a Mechanics,
        modifiers: &ModifierIndex<'a>,
        events: &EventNames<'a>,
        requests: &Requests<'a>,
        ids: &mut std::ops::RangeFrom<u32>,
    ) -> Result<(), String> {
        let modifier = |id: &String| {
            modifiers
                .resolve(id)
                .ok_or_else(|| format!("unknown modifier {id} for {owner:?}"))
        };
        let mut choices = Choices {
            selections: Vec::with_capacity(self.definitions.len()),
            auto_profile: m.auto_profiles.get(&owner),
            ultimate_override: m
                .auto_profiles
                .get(&owner)
                .and_then(|p| p.ultimate_override.as_ref())
                .map(|(id, n)| modifier(id).map(|key| (key, *n)))
                .transpose()?,
            free_skill: m
                .free_skill_modifiers
                .get(&owner)
                .map(modifier)
                .transpose()?,
            substitute: m
                .skill_point_substitutes
                .get(&owner)
                .map(modifier)
                .transpose()?,
            ..Choices::default()
        };
        // 仅唯一匹配可以直接取槽位。同名候选保留按顺序筛选或报歧义的语义。
        if let Some(names) = &self.names {
            for (&name, ids) in names.iter() {
                if let ([slot], Some(refs)) = (ids.as_slice(), requests.get(name)) {
                    choices.requests.extend(refs.iter().map(|&r| (r, *slot)));
                }
            }
        }
        let unique = |name: &str, kind: ActionKind| {
            let mut hits = self.named(name);
            match (hits.next(), hits.next()) {
                (Some((id, a)), None) if a.kind == kind => Ok(id),
                _ => Err(format!("invalid sequence action {owner:?}/{name}")),
            }
        };
        if let Some(rule) = m.combo_sequences.get(&owner) {
            choices.combo = Some(BoundCombo {
                config: rule,
                ultimate: unique(&rule.ultimate, ActionKind::Ultimate)?,
                broken: unique(&rule.broken, ActionKind::FollowUp)?,
                intact: unique(&rule.intact, ActionKind::FollowUp)?,
            });
        }
        if let Some(rule) = m.charge_sequences.get(&owner) {
            choices.charge = Some(BoundCharge {
                config: rule,
                ultimate: unique(&rule.ultimate, ActionKind::Ultimate)?,
                charge: unique(&rule.charge, ActionKind::FollowUp)?,
                release: unique(&rule.release, ActionKind::FollowUp)?,
            });
        }
        if let Some(rule) = m.breath_sequences.get(&owner) {
            choices.breath = Some(BoundBreath {
                config: rule,
                breath: unique(&rule.breath, ActionKind::Skill)?,
                claw: unique(&rule.claw, ActionKind::Basic)?,
                finish: unique(&rule.finish, ActionKind::Skill)?,
            });
        }
        if let Some(rule) = m.basic_enhancements.get(&owner) {
            choices.enhancement = Some(
                [&rule.enhance, &rule.cancel]
                    .map(|id| self.find(id, |_| true).expect("强化与取消动作已经校验")),
            );
        }
        if let Some(rule) = m.assist_skills.get(&owner) {
            choices.assist = self.find(&rule.action, |a| a.kind == ActionKind::Skill);
            choices.refresh = self.named(&rule.refresh_action).map(|(id, _)| id).collect();
        }

        if let Some(star) = m.finale.as_ref().filter(|s| s.owner == owner) {
            choices.elation = self.find(&star.action, |a| a.kind == ActionKind::Elation);
        } else if let Some(p) = m
            .aha_moment
            .as_ref()
            .and_then(|r| r.performers.iter().find(|p| p.owner == owner))
        {
            choices.elation = self.find(&p.action, |a| a.kind == ActionKind::Elation);
            choices.promoted = p
                .promoted_action
                .as_ref()
                .and_then(|id| self.find(id, |a| a.kind == ActionKind::Elation));
        }
        let form = m.transformations.values().find(|r| r.entity_id == owner);
        if let Some(form) = form {
            for (name, checks) in &form.actions {
                let id = self
                    .find(name, |_| true)
                    .ok_or_else(|| format!("unknown transformation skill {owner:?}/{name}"))?;
                choices.priority.push((id, checks));
            }
        }
        let profile = m.battle_profiles.get(&owner).or_else(|| {
            m.transformations.iter().find_map(|(id, form)| {
                (form.entity_id == owner)
                    .then(|| m.battle_profiles.get(id))
                    .flatten()
            })
        });
        let scores = m.break_blast_targets.get(&owner);
        let stance = if let Some((skill, basic, key, enhanced)) =
            choices.auto_profile.and_then(|p| p.health_stance.as_ref())
        {
            unique(skill, ActionKind::Skill)?;
            unique(basic, ActionKind::Basic)?;
            let normal = scores
                .and_then(|s| s.get(basic))
                .copied()
                .ok_or_else(|| format!("missing stance attack {owner:?}/{basic}"))?;
            Some((skill, basic, modifier(key)?, *enhanced, normal))
        } else {
            None
        };
        for (slot, a) in self.entries() {
            let friendly = m
                .ally_target_actions
                .get(&owner)
                .is_some_and(|ids| ids.contains(&a.id));
            let mut targets = EnemyTargets::analyze(&a.effects);
            let preparation = match a.effects.first() {
                Some(Effect::PrepareSkill {
                    max_uses_per_turn,
                    count_free_sp,
                }) => {
                    if *max_uses_per_turn == 0
                        || a.kind != ActionKind::Skill
                        || a.energy_gain != 0.
                        || a.sp_gain != 0
                        || choices.assist == Some(slot)
                        || choices.enhancement.is_some_and(|pair| pair.contains(&slot))
                        || choices
                            .breath
                            .is_some_and(|r| r.breath == slot || r.finish == slot)
                        || m.request_only_actions
                            .get(&owner)
                            .is_some_and(|ids| ids.contains(&a.id))
                        || a.effects[1..].iter().any(|e| {
                            matches!(
                                e,
                                Effect::PrepareSkill { .. }
                                    | Effect::ContinueTurn
                                    | Effect::SelectNextEnemy { .. }
                            )
                        })
                    {
                        return Err(format!("invalid skill preparation {owner:?}/{}", a.id));
                    }
                    Some(Preparation {
                        max_uses_per_turn: *max_uses_per_turn,
                        count_free_sp: *count_free_sp,
                        needs_enemy: !friendly && targets.primary,
                    })
                }
                _ if a
                    .effects
                    .iter()
                    .any(|e| matches!(e, Effect::PrepareSkill { .. })) =>
                {
                    return Err(format!("misplaced skill preparation {owner:?}/{}", a.id));
                }
                _ => None,
            };
            let blast = m
                .auto_blast_attacks
                .get(&owner)
                .and_then(|r| r.get(&a.id))
                .map(|rule| {
                    let score = |id: &str| {
                        scores
                            .and_then(|s| s.get(id))
                            .copied()
                            .ok_or_else(|| format!("missing blast score {owner:?}/{id}"))
                    };
                    let [basic, skill] = rule
                        .precheck
                        .unwrap_or([score(&rule.attack)?, score(&a.id)?]);
                    Ok::<_, String>((rule, basic, skill))
                })
                .transpose()?;
            let marked = m
                .auto_marked_attacks
                .get(&owner)
                .and_then(|r| r.get(&a.id))
                .and_then(|rule| Some((rule, *scores?.get(&rule.attack)?)))
                .map(|(rule, score)| modifier(&rule.modifier).map(|id| (rule, score, id)))
                .transpose()?;
            let requirement = m
                .action_modifier_requirements
                .get(&owner)
                .and_then(|r| r.get(&a.id))
                .map(|(name, required)| modifier(name).map(|id| (id, *required)))
                .transpose()?;
            let skip = m
                .auto_skip_with_modifier
                .get(&owner)
                .and_then(|r| r.get(&a.id))
                .map(|name| {
                    modifier(name).map(|id| {
                        (
                            id,
                            m.auto_skip_below_sp
                                .get(&owner)
                                .and_then(|r| r.get(&a.id))
                                .copied(),
                        )
                    })
                })
                .transpose()?;
            let ally = m.ally_action_rules.get(&owner).and_then(|r| r.get(&a.id));
            let ally_status = ally
                .and_then(|r| r.required_status.as_ref())
                .map(|(name, minimum)| modifier(name).map(|id| (id, *minimum)))
                .transpose()?;
            let auto_target_lock = ally
                .and_then(|r| r.auto_target_lock.as_ref())
                .map(modifier)
                .transpose()?;
            let bonuses = ally
                .into_iter()
                .flat_map(|r| &r.score_modifiers)
                .filter_map(|(key, add, mul)| Some((modifiers.resolve(key)?, *add, *mul)))
                .collect();
            let strong = m
                .strong_enemy_targets
                .get(&owner)
                .and_then(|r| r.get(&a.id));
            let mark = strong
                .or_else(|| m.enemy_target_modifiers.get(&owner)?.get(&a.id))
                .and_then(|id| modifiers.resolve(id));
            let heal = m.auto_healing.get(&owner).and_then(|r| r.get(&a.id));
            targets.cast &= preparation.is_none()
                && matches!(a.kind, ActionKind::Basic | ActionKind::Skill)
                && !m
                    .self_target_actions
                    .get(&owner)
                    .is_some_and(|actions| actions.contains(&a.id));
            choices.selections.push(Selection {
                profile: super::operations::ActionProfile::bind(
                    a,
                    profile,
                    friendly,
                    ids.next().unwrap(),
                ),
                preparation,
                stance_basic: stance.and_then(|(_, basic, key, enhanced, _)| {
                    (basic == &a.id).then_some((key, enhanced))
                }),
                stance_skill: stance
                    .and_then(|(skill, _, _, _, normal)| (skill == &a.id).then_some(normal)),
                priority_attack: choices
                    .auto_profile
                    .is_some_and(|p| p.priority_attacks.contains(&a.id)),
                check_points: choices
                    .auto_profile
                    .is_some_and(|p| p.checked_skills.contains(&a.id)),
                ally,
                bonuses,
                mark,
                required_enemy_mark: m
                    .required_enemy_marks
                    .get(&owner)
                    .and_then(|r| r.get(&a.id))
                    .map(modifier)
                    .transpose()?,
                strong: strong.is_some(),
                targets,
                friendly,
                weights: m.ally_target_weights.get(&owner).and_then(|r| r.get(&a.id)),
                preference: m.ally_preferences.get(&owner).and_then(|r| r.get(&a.id)),
                enemy: m.enemy_scores.get(&owner).and_then(|r| r.get(&a.id)),
                enemy_bonuses: choices
                    .auto_profile
                    .and_then(|p| p.enemy_bonuses.get(&a.id))
                    .map_or(&[], Vec::as_slice),
                designation: m
                    .finale
                    .as_ref()
                    .filter(|f| f.owner == owner)
                    .and_then(|f| f.designation.as_ref())
                    .filter(|r| r.action == a.id),
                scoring: scores.and_then(|r| r.get(&a.id)).copied(),
                heal_attack: match heal {
                    Some(
                        AutoHeal::CompareAttack { attack, .. }
                        | AutoHeal::SummonOrCleanse { attack }
                        | AutoHeal::SummonOrRestore { attack, .. },
                    ) => scores.and_then(|r| r.get(attack)).copied(),
                    _ => None,
                },
                event_name: events.lookup(&a.id),
                requirement,
                skip,
                ally_status,
                auto_target_lock,
                form_checks: form.and_then(|r| r.required.get(&a.id)).map(Vec::as_slice),
                enhanced_form_basic: m
                    .resource_forms
                    .get(&owner)
                    .is_some_and(|f| f.enhanced_basic == a.id),
                ability: m.insert_ability(owner, &a.id),
                priorities: m
                    .insert_action_priorities
                    .get(&owner)
                    .into_iter()
                    .flatten()
                    .filter(|r| r.action == a.id)
                    .collect(),
                request_only: m
                    .request_only_actions
                    .get(&owner)
                    .is_some_and(|ids| ids.contains(&a.id)),
                blast,
                marked,
                heal,
            });
        }
        if let Some(slot) = Arc::get_mut(&mut self.choices) {
            *slot = choices;
        } else {
            self.choices = Arc::new(choices);
        }
        Ok(())
    }

    pub(super) fn get(&self, id: ActionId) -> &'a Action {
        &self.definitions[id.0]
    }

    /// 预选槽位属于原动作表。换表后即使名称和下标相同，也不能沿用旧选择。
    pub(super) fn still_binds(&self, id: ActionId, original: &Action) -> bool {
        self.definitions
            .get(id.0)
            .is_some_and(|current| std::ptr::eq(current, original))
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'a, Action> {
        self.definitions.iter()
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (ActionId, &'a Action)> {
        self.iter().enumerate().map(|(i, a)| (ActionId(i), a))
    }

    /// 按声明名枚举候选，供请求绑定和同名动作消歧。已绑定的声明优先取缓存槽位。
    /// 已有当前表的 `ActionId` 时直接用 `get`，遍历动作并保留编号用 `entries`。
    pub(super) fn named(&self, name: &str) -> impl Iterator<Item = (ActionId, &'a Action)> + '_ {
        let slot = match self.definitions {
            [only] => (only.id == name).then_some(ActionId(0)),
            _ => self.choices.requests.get(&Declaration(name)).copied(),
        };
        let other = match slot {
            Some(_) => None,
            None => self.names.as_ref().and_then(|names| names.get(name)),
        };
        slot.into_iter()
            .chain(other.into_iter().flatten().copied())
            .map(|id| (id, self.get(id)))
    }

    /// 从同名候选中选出首个满足条件的槽位。需要唯一动作时还要检查是否存在第二项。
    /// 已有当前表的 `ActionId` 时用 `get`。转阶段换表后应从新表重新绑定。
    pub(super) fn find(
        &self,
        name: &str,
        mut accepts: impl FnMut(&Action) -> bool,
    ) -> Option<ActionId> {
        self.named(name)
            .find_map(|(id, action)| accepts(action).then_some(id))
    }
}

/// 引擎生成的合法操作，或已通过当前决策窗口校验的手动选择。
#[derive(Clone, Copy)]
pub(super) struct BoundOperation {
    pub(super) actor: UnitId,
    pub(super) action: ActionId,
}

/// 监听器按全场名称匹配，覆盖不同单位的同名技能及状态、独立事件等来源。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct EventNameId(usize);

#[derive(Clone, Default)]
pub(super) struct EventNames<'a>(Option<Arc<HashMap<&'a str, EventNameId>>>);

impl<'a> EventNames<'a> {
    /// 建场时把监听声明的名称登记为 `EventNameId`。匹配事件时直接比较已绑定的编号。
    pub(super) fn bind(&mut self, name: &'a str) -> EventNameId {
        let names = Arc::make_mut(self.0.get_or_insert_with(Arc::default));
        let next = EventNameId(names.len());
        *names.entry(name).or_insert(next)
    }

    /// 按事件名查询监听编号。动作已绑定时沿用其 `event_name`。
    /// `EventNameId` 在本场按名称共享，不能用单个动作表的 `ActionId` 代替。
    pub(super) fn lookup(&self, name: &str) -> Option<EventNameId> {
        self.0.as_ref()?.get(name).copied()
    }
}
