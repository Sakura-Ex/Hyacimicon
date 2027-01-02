//! 技能定义、决策槽位与事件来源名称的绑定。
use super::declarations::Declaration;
use super::{modifier_index::ModifierIndex, ModifierId};
use super::{Action, ActionKind, BreathSequence, ChargeSequence, ComboSequence, Effect, Mechanics};
use super::{AllyActionRule, AllyPreference, DesignationRules, EnemyScore};
use crate::model::action_rule;
use crate::model::{AutoBlastAttack, AutoHeal, AutoMarkedAttack, BlastScoring, Condition, UnitId};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

use super::operations::ActionProfile;
use crate::entries::Entries;
use crate::model::{EnemyTargets, TargetSide};
use crate::model::{
    InputPermission, InsertAbilityRule, InsertActionRule, Lifecycle, RequestKind, SkillAudience,
};

type Names<'a> = HashMap<&'a str, Entries<ActionId>>;

/// 当前执行者动作表中的下标。与单位实例或召唤轴一起使用，换阶段时清理旧请求。
/// 沿用切片的索引宽度，外部操作可无损往返。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ActionId(pub(super) usize);

/// 专用请求各有自己的错误上下文，查找时保留失败原因。
pub(super) enum RequestError {
    Unknown,
    WrongKind,
    Ambiguous,
}

impl InsertActionRule {
    /// 行动档位只能登记在可进入行动队列的请求上。每张表各自绑定匹配的槽位。
    pub(super) fn matches_action(&self, action: &Action) -> bool {
        self.action == action.id
            && !matches!(
                self.kind,
                RequestKind::FollowUp | RequestKind::InsertEffects
            )
            && self.kind.action_kinds().contains(&action.kind)
    }
}

impl InsertAbilityRule {
    /// 救援使用纯效果。追击和纯效果均支持出队条件。
    pub(super) fn accepts(&self, kind: ActionKind) -> bool {
        kind == ActionKind::InsertEffects
            || (self.priority != crate::model::InsertAbilityPriority::ReviveAlly
                && (kind == ActionKind::FollowUp
                    || self.condition.is_none() && kind == ActionKind::Skill))
    }
}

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
}

/// 动作表绑定时确定的起手窗口。后续点名由对应的选人节点单独打开。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Opening {
    Unbound,
    /// 旧脚本的表达式和监听器可读取默认敌人，菜单不接受点名。
    ImplicitEnemy,
    AfterLaunch,
    OptionalEnemy,
    Enemy,
    Ally,
}

impl Opening {
    pub(super) fn required(self) -> bool {
        matches!(self, Self::Enemy | Self::Ally)
    }

    pub(super) fn accepts_enemy(self) -> bool {
        matches!(self, Self::Enemy | Self::OptionalEnemy)
    }
}

/// 每个动作槽只读取所属单位的选招规则。
pub(super) struct Selection<'a> {
    /// 动作执行期间可登记终结技的队员范围。
    pub input_permission: InputPermission,
    pub profile: ActionProfile,
    pub automatic: Option<&'a crate::model::AutoActionRule>,
    pub ally: Option<&'a AllyActionRule>,
    pub designation: Option<&'a DesignationRules>,
    pub opening: Opening,
    pub targets: EnemyTargets,
    pub preparation: Option<Preparation>,
    pub weights: Option<&'a BTreeMap<UnitId, f64>>,
    pub preference: Option<&'a AllyPreference>,
    pub bonuses: Vec<(ModifierId, f64, f64)>,
    pub enemy: Option<&'a EnemyScore>,
    pub scoring: Option<BlastScoring>,
    pub strong: bool,
    pub mark: Option<ModifierId>,
    /// 主目标必须持有当前施放者施加的这个状态。
    pub required_enemy_mark: Option<ModifierId>,
    pub comparison: Option<EventNameId>,
    pub heal_attack: Option<BlastScoring>,
    pub request_only: bool,
    pub event_name: Option<EventNameId>,
    /// 按当前动作表预先确定各状态启用的同类动作。
    pub replacements: Option<Box<Replacements>>,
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

pub(super) struct Replacements {
    pub default_allowed: bool,
    pub by_modifier: BTreeMap<ModifierId, bool>,
}

/// 规则跟随动作表一起替换。同名动作仅在当前表内解析。
#[derive(Default)]
pub(super) struct Choices<'a> {
    pub combo: Option<BoundCombo<'a>>,
    pub charge: Option<BoundCharge<'a>>,
    pub breath: Option<BoundBreath<'a>>,
    pub free_skill: Option<ModifierId>,
    pub substitute: Option<ModifierId>,
    pub assist: Option<ActionId>,
    pub enhancement: Option<[ActionId; 2]>,
    pub overrides: Vec<super::operations::BoundOverride>,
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
    bound: Option<Arc<BoundActions<'a>>>,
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
            bound: None,
        }
    }

    pub(super) fn bind(
        &mut self,
        owner: UnitId,
        m: &'a Mechanics,
        modifiers: &ModifierIndex<'a>,
        events: &EventNames<'a>,
        ids: &mut std::ops::RangeFrom<u32>,
    ) -> Result<(), String> {
        let modifier = |id: &String| {
            modifiers
                .resolve(id)
                .ok_or_else(|| format!("unknown modifier {id} for {owner:?}"))
        };
        let optional_modifier = |name: Option<&String>| name.map(modifier).transpose();
        let mut choices = Choices {
            selections: Vec::with_capacity(self.definitions.len()),
            overrides: self.bind_overrides(owner, m, modifiers)?,
            free_skill: optional_modifier(m.free_skill_modifiers.get(&owner))?,
            substitute: optional_modifier(m.skill_point_substitutes.get(&owner))?,
            ..Choices::default()
        };
        let unique = |name: &str, kind: ActionKind| match *self.named(name) {
            [id] if self.get(id).kind == kind => Ok(id),
            _ => Err(format!("invalid sequence action {owner:?}/{name}")),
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
            choices.enhancement = Some([&rule.enhance, &rule.cancel].map(|id| {
                self.find(id, |a| a.kind == ActionKind::Skill)
                    .expect("强化与取消动作已经校验")
            }));
        }
        if let Some(rule) = m.assist_skills.get(&owner) {
            choices.assist = self.find(&rule.action, |a| a.kind == ActionKind::Skill);
            choices.refresh = self.named(&rule.refresh_action).to_vec();
        }

        let elation = |name: &str| self.find(name, |a| a.kind == ActionKind::Elation);
        let finale = m.finale.as_ref().filter(|s| s.owner == owner);
        if let Some(star) = finale {
            choices.elation = elation(&star.action);
        } else if let Some(p) = m
            .aha_moment
            .as_ref()
            .and_then(|r| r.performers.iter().find(|p| p.owner == owner))
        {
            choices.elation = elation(&p.action);
            choices.promoted = p.promoted_action.as_deref().and_then(elation);
        }
        let form = m.transformations.values().find(|r| r.entity_id == owner);
        if let Some(form) = form {
            for (name, checks) in &form.actions {
                let id = self
                    .find(name, |a| a.kind.is_turn_action())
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
        let priorities = m.insert_action_priorities.get(&owner);
        let resource_form = m.resource_forms.get(&owner);
        let scores = m.break_blast_targets.get(&owner);
        let score = |id: &str| scores?.get(id).copied();
        let required_score =
            |id: &str| score(id).ok_or_else(|| format!("missing blast score {owner:?}/{id}"));
        for (slot, a) in self.entries() {
            let id = a.id.as_str();
            let listed = |actions: &BTreeMap<UnitId, BTreeSet<String>>| {
                actions.get(&owner).is_some_and(|set| set.contains(id))
            };
            let blast = match action_rule(owner, id, &m.auto_blast_attacks) {
                Some(r) => Some((r, required_score(&r.attack)?, required_score(id)?)),
                None => None,
            };
            let marked = action_rule(owner, id, &m.auto_marked_attacks)
                .and_then(|r| score(&r.attack).map(|s| (r, s)))
                .map(|(r, s)| modifier(&r.modifier).map(|key| (r, s, key)))
                .transpose()?;
            let requirement = action_rule(owner, id, &m.action_modifier_requirements)
                .map(|(name, required)| modifier(name).map(|key| (key, *required)))
                .transpose()?;
            let skip = optional_modifier(action_rule(owner, id, &m.auto_skip_with_modifier))?
                .map(|key| (key, action_rule(owner, id, &m.auto_skip_below_sp).copied()));
            let ally = action_rule(owner, id, &m.ally_action_rules);
            let ally_status = ally
                .and_then(|r| r.required_status.as_ref())
                .map(|(name, minimum)| modifier(name).map(|id| (id, *minimum)))
                .transpose()?;
            let auto_target_lock =
                optional_modifier(ally.and_then(|r| r.auto_target_lock.as_ref()))?;
            let bonuses = ally
                .into_iter()
                .flat_map(|r| &r.score_modifiers)
                .filter_map(|(key, add, mul)| Some((modifiers.resolve(key)?, *add, *mul)))
                .collect();
            let strong = action_rule(owner, id, &m.strong_enemy_targets);
            let mark = strong
                .or_else(|| action_rule(owner, id, &m.enemy_target_modifiers))
                .and_then(|name| modifiers.resolve(name));
            let heal = action_rule(owner, id, &m.auto_healing);
            if let Some(selection) = a.preselection {
                selection.validate()?;
            }
            let declared = a.declared_targets();
            let center = declared
                .primary_side()
                .map_err(|reason| format!("{reason} {owner:?}/{id}"))?;
            let friendly = center == Some(TargetSide::Friendly) || listed(&m.ally_target_actions);
            let request_only = listed(&m.request_only_actions);
            let mut targets = declared.enemy;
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
                        || request_only
                        || a.effects[1..].iter().any(|e| {
                            e.is_turn_selection()
                                || matches!(e, Effect::PrepareSkill { .. } | Effect::ContinueTurn)
                        })
                    {
                        return Err(format!("invalid skill preparation {owner:?}/{}", a.id));
                    }
                    Some(Preparation {
                        max_uses_per_turn: *max_uses_per_turn,
                        count_free_sp: *count_free_sp,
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
            let self_target = listed(&m.self_target_actions);
            let audience = profile
                .and_then(|p| p.audiences.get(&a.id))
                .copied()
                .or(friendly.then_some(SkillAudience::SingleAlly))
                .or(self_target.then_some(SkillAudience::Caster));
            targets.cast &= preparation.is_none()
                && a.kind.is_turn_action()
                && !self_target
                && audience.is_none_or(|v| v == SkillAudience::Opponent);
            let required_enemy_mark =
                optional_modifier(action_rule(owner, id, &m.required_enemy_marks))?;
            // 连击的子动作沿用外层绑定。蓄力和逐段点名的终结技在启动后才开放选择。
            let opening = if choices.combo.is_some_and(|r| r.ultimate == slot) {
                Opening::Enemy
            } else if choices.charge.is_some_and(|r| r.ultimate == slot)
                || a.next_target_segment(0).is_some()
            {
                Opening::AfterLaunch
            } else if friendly {
                Opening::Ally
            } else if required_enemy_mark.is_some() || targets.requires_primary() {
                Opening::Enemy
            } else if targets.accepts_primary() {
                Opening::OptionalEnemy
            } else if preparation.is_some() || choices.assist == Some(slot) {
                Opening::Unbound
            } else {
                Opening::ImplicitEnemy
            };
            let automatic = action_rule(owner, id, &m.automatic_actions);
            let comparison = match (blast, marked, heal) {
                (Some((rule, ..)), _, _) => Some(&rule.attack),
                (_, Some((rule, ..)), _) => Some(&rule.attack),
                (_, _, Some(AutoHeal::CompareAttack { attack, .. })) => Some(attack),
                _ => automatic
                    .and_then(|a| a.compare_enemy_scores.as_ref())
                    .map(|r| &r.attack),
            }
            .and_then(|name| events.lookup(name));
            choices.selections.push(Selection {
                comparison,
                opening,
                targets,
                preparation,
                automatic,
                input_permission: m.input_permission(owner, a),
                profile: ActionProfile::bind(a, profile, audience, friendly, ids.next().unwrap()),
                ally,
                bonuses,
                mark,
                required_enemy_mark,
                strong: strong.is_some(),
                weights: action_rule(owner, id, &m.ally_target_weights),
                preference: action_rule(owner, id, &m.ally_preferences),
                enemy: action_rule(owner, id, &m.enemy_scores),
                designation: finale
                    .and_then(|f| f.designation.as_ref())
                    .filter(|r| r.action == id),
                scoring: score(id),
                heal_attack: match heal {
                    Some(AutoHeal::CompareAttack { attack, .. }) => score(attack),
                    _ => None,
                },
                event_name: events.lookup(a.lifecycle_name()),
                replacements: (a.kind.is_turn_action() && !m.action_replacements.is_empty()).then(
                    || {
                        let mut default_allowed = true;
                        let mut by_modifier = BTreeMap::new();
                        for (mark, names) in &m.action_replacements {
                            let included = names.contains(&a.id);
                            default_allowed &= !included;
                            if included
                                || self
                                    .iter()
                                    .any(|other| other.kind == a.kind && names.contains(&other.id))
                            {
                                if let Some(key) = modifiers.resolve(mark) {
                                    by_modifier.insert(key, included);
                                }
                            }
                        }
                        Box::new(Replacements {
                            default_allowed,
                            by_modifier,
                        })
                    },
                ),
                requirement,
                skip,
                ally_status,
                auto_target_lock,
                form_checks: form.and_then(|r| r.required.get(id)).map(Vec::as_slice),
                enhanced_form_basic: resource_form.is_some_and(|f| f.enhanced_basic == id),
                ability: m.insert_ability(owner, id).filter(|r| r.accepts(a.kind)),
                priorities: priorities
                    .into_iter()
                    .flatten()
                    .filter(|r| r.matches_action(a))
                    .collect(),
                request_only,
                blast,
                marked,
                heal,
            });
        }
        let mut slots = HashMap::<_, Entries<ActionId>>::new();
        for (slot, action) in self.entries() {
            slots
                .entry(events.known(&action.id))
                .or_default()
                .push(slot);
        }
        self.bound = Some(Arc::new(BoundActions {
            names: events.clone(),
            slots,
        }));
        self.names = None;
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

    /// 以当前动作表的声明顺序返回同名槽位。调用方可以匹配单元素切片来检查唯一性。
    pub(super) fn named(&self, name: &str) -> &[ActionId] {
        if let Some(table) = &self.bound {
            return table
                .names
                .lookup(name)
                .and_then(|id| table.slots.get(&id))
                .map_or(&[], Entries::as_slice);
        }
        match self.definitions {
            [only] if only.id == name => &[ActionId(0)],
            _ => self
                .names
                .as_ref()
                .and_then(|m| m.get(name))
                .map_or(&[], Entries::as_slice),
        }
    }

    /// 先按允许的类别缩小同名候选集。费用、权限和目标只检查最终选中的槽位。
    fn matching<'t>(
        &'t self,
        named: &'t [ActionId],
        kinds: &'t [ActionKind],
    ) -> impl Iterator<Item = ActionId> + 't {
        named
            .iter()
            .copied()
            .filter(move |&id| kinds.contains(&self.get(id).kind))
    }

    /// 普通请求按声明顺序选定首个同名且种类匹配的动作。入队后沿用该槽位。
    pub(super) fn requested(&self, name: &str, kind: RequestKind) -> Result<ActionId, String> {
        let named = self.named(name);
        let kinds = kind.action_kinds();
        self.matching(named, kinds).next().ok_or_else(|| {
            if named.is_empty() {
                return format!("unknown requested action {name}");
            }
            let found: Vec<_> = named.iter().map(|&id| self.get(id).kind).collect();
            format!("requested action {name:?} for {kind:?} requires {kinds:?}, found {found:?}")
        })
    }

    /// 持续监听及指定目标的请求必须能确定唯一的同类动作。
    pub(super) fn unique_request(
        &self,
        name: &str,
        kinds: &[ActionKind],
    ) -> Result<ActionId, RequestError> {
        let named = self.named(name);
        if named.is_empty() {
            return Err(RequestError::Unknown);
        }
        let mut matches = self.matching(named, kinds);
        let slot = matches.next().ok_or(RequestError::WrongKind)?;
        if matches.next().is_some() {
            return Err(RequestError::Ambiguous);
        }
        Ok(slot)
    }

    /// 从同名候选中选出首个满足条件的槽位。
    /// 已有当前表的 `ActionId` 时用 `get`。转阶段换表后应从新表重新绑定。
    pub(super) fn find(
        &self,
        name: &str,
        mut accepts: impl FnMut(&Action) -> bool,
    ) -> Option<ActionId> {
        self.named(name)
            .iter()
            .copied()
            .find(|&i| accepts(self.get(i)))
    }
}

pub(super) static EVENT_ORIGIN: &str = "event";
pub(super) static OPENING_HP: &str = "opening_hp_loss";
pub(super) static OPENING_SHIELD: &str = "opening_shield";

struct BoundActions<'a> {
    names: EventNames<'a>,
    slots: HashMap<EventNameId, Entries<ActionId>>,
}

/// 同一场景内按完整名称分配。身份与单位、动作类别、表内下标相互独立。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct EventNameId(usize);

#[derive(Clone, Default)]
struct Symbols<'a> {
    external: HashMap<&'a str, EventNameId>,
    declarations: HashMap<Declaration<'a>, EventNameId>,
    entries: Vec<(&'a str, bool)>,
    effects: HashMap<crate::model::EffectKind, EventNameId>,
    deferred: HashMap<Declaration<'a, [Effect]>, &'a [Effect]>,
    abilities: HashMap<EventNameId, &'a super::AbilityLifecycle>,
}

#[derive(Clone, Default)]
pub(super) struct EventNames<'a>(Arc<Symbols<'a>>);

impl<'a> EventNames<'a> {
    /// 建场期间按内容合并同名声明。分支和各阶段的动作表共享冻结后的编号。
    pub(super) fn bind(&mut self, name: &'a str) -> EventNameId {
        let names = Arc::make_mut(&mut self.0);
        let id = *names.external.entry(name).or_insert_with(|| {
            let id = EventNameId(names.entries.len());
            names.entries.push((name, name.trim().is_empty()));
            id
        });
        if let Some(kind) = crate::model::EffectKind::from_name(name) {
            names.effects.insert(kind, id);
        }
        names.declarations.insert(Declaration(name), id);
        id
    }

    pub(super) fn effect(&self, kind: crate::model::EffectKind) -> Option<EventNameId> {
        self.0.effects.get(&kind).copied()
    }
    pub(super) fn bind_deferred(&mut self, effects: &'a [Effect]) {
        Arc::make_mut(&mut self.0)
            .deferred
            .insert(Declaration(effects), effects);
    }

    /// 延迟任务借用场景中登记的原列表，保留每个子声明的绑定地址。
    pub(super) fn deferred(&self, effects: &[Effect]) -> std::borrow::Cow<'a, [Effect]> {
        match self.0.deferred.get(&Declaration(effects)) {
            Some(list) => std::borrow::Cow::Borrowed(*list),
            None => std::borrow::Cow::Owned(effects.to_vec()),
        }
    }

    pub(super) fn origin(&self, name: &str) -> std::borrow::Cow<'a, str> {
        match self.0.declarations.get(&Declaration(name)) {
            Some(id) => std::borrow::Cow::Borrowed(self.0.entries[id.0].0),
            None => std::borrow::Cow::Owned(name.to_owned()),
        }
    }

    pub(super) fn bind_ability(&mut self, name: &'a str, rule: &'a super::AbilityLifecycle) {
        let id = self.bind(name);
        Arc::make_mut(&mut self.0).abilities.insert(id, rule);
    }

    pub(super) fn ability(&self, name: &str) -> Option<(EventNameId, &'a super::AbilityLifecycle)> {
        let id = self.lookup(name)?;
        Some((id, *self.0.abilities.get(&id)?))
    }

    /// 仅用于由场景借用且已登记的定义。接受联动回调临时效果的入口使用 lookup。
    pub(super) fn known(&self, name: &str) -> EventNameId {
        self.0.declarations[&Declaration(name)]
    }

    pub(super) fn blank(&self, name: &str) -> bool {
        self.0
            .declarations
            .get(&Declaration(name))
            .map_or_else(|| name.trim().is_empty(), |id| self.0.entries[id.0].1)
    }

    pub(super) fn same(&self, left: &str, right: &str) -> bool {
        match (self.lookup(left), self.lookup(right)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    /// 场景外临时构造的表达式可按内容解析。声明地址始终由只读场景借用保证有效。
    pub(super) fn lookup(&self, name: &str) -> Option<EventNameId> {
        self.0
            .declarations
            .get(&Declaration(name))
            .copied()
            .or_else(|| self.0.external.get(name).copied())
    }
}

#[cfg(test)]
mod binding_tests {
    use super::*;
    use std::borrow::Cow;

    #[test]
    fn declarations_share_names_but_tables_own_their_slots() -> Result<(), String> {
        let first = [
            Action::insert_effects("shared", vec![]),
            Action::insert_effects("shared", vec![]),
        ];
        let second = [
            Action::insert_effects("other", vec![]),
            Action::insert_effects("shared", vec![]),
        ];
        let request = String::from("shared");
        let missing = String::from("missing");
        let mut names = EventNames::default();
        let shared = names.bind(&request);
        names.bind(&missing);
        for action in first.iter().chain(&second) {
            names.bind(&action.id);
        }
        assert_eq!(shared, names.known(&first[0].id));
        assert_ne!(shared, names.known(&second[0].id));
        let rules = Mechanics::default();
        let index = ModifierIndex::new(&rules);
        let mut table = ActionTable::new(&first);
        table.bind(UnitId(0), &rules, &index, &names, &mut (1..))?;
        let fork = table.clone();
        table = ActionTable::new(&second);
        table.bind(UnitId(0), &rules, &index, &names, &mut (3..))?;
        assert_eq!(fork.named(&request), &[ActionId(0), ActionId(1)]);
        assert_eq!(table.named(&request), &[ActionId(1)]);
        assert!(!table.still_binds(ActionId(1), fork.get(ActionId(1))));
        assert!(table.named(&missing).is_empty());
        assert!(matches!(
            fork.unique_request(&request, &[ActionKind::InsertEffects]),
            Err(RequestError::Ambiguous)
        ));
        let mut other = EventNames::default();
        other.bind(&missing);
        assert_eq!(other.lookup(&request), None);
        Ok(())
    }

    #[test]
    fn deferred_tasks_retain_the_registered_declaration() {
        let list = [Effect::request_insert_effects("later")];
        let mut names = EventNames::default();
        names.bind_deferred(&list);
        let fork = names.clone();
        assert!(
            matches!(fork.deferred(&list), Cow::Borrowed(body) if std::ptr::eq(body, list.as_slice()))
        );
        assert!(matches!(fork.deferred(&list.clone()), Cow::Owned(_)));
    }
}
