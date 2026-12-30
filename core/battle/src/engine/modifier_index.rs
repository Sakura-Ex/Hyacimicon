//! 战斗初始化时统一编号配置状态和击破状态。效果及表达式按输入名称解析一次，
//! 后续逐实例匹配、关联规则查询和清理均使用本场编号。
use super::declarations::Declaration;
use super::*;
use crate::modifiers::{ActiveModifier, ModifierDefinition, ModifierState};
use std::{collections::HashMap, sync::Arc};

/// 同名状态共用一份规则。击破状态的定义由元素结算提供。
#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub name: &'a str,
    pub definition: Option<&'a ModifierDefinition>,
    pub status: Option<&'a StatusRule>,
    pub other_dispellable: Option<bool>,
    pub control_action: Option<&'a Action>,
    pub weaknesses: &'a [Element],
    pub share: Option<f64>,
    pub attack_share: Option<crate::model::AttackShareRecipient>,
    pub team_share: Option<Option<f64>>,
    pub death_guard: Option<f64>,
    pub heal_first: bool,
    pub control_resist: bool,
    pub triggers: &'a [ModifierTrigger],
    pub target_triggers: &'a [ModifierTrigger],
    pub priority_triggers: &'a [(i32, ModifierTrigger)],
    pub priority_target_triggers: &'a [(i32, ModifierTrigger)],
    pub snapshot_element: Option<Element>,
}

type ImplantBindings<'a> = HashMap<Declaration<'a>, Box<[(u8, ModifierId)]>>;

/// 各分支共享按名称排序的只读切片。下标即编号，无须为反查再建一张表。
#[derive(Clone)]
pub(super) struct ModifierIndex<'a> {
    pub(super) promotion: Option<ModifierId>,
    pub(super) designation: Option<ModifierId>,
    pub(super) emanator: Option<ModifierId>,
    /// 即使没有角色监听器，受击治疗也需要记录整次攻击的受击者。
    pub has_hit_healing: bool,
    pub has_team_hp_conversion: bool,
    pub has_slow_crit: bool,
    pub target_attack_damage: bool,
    /// 命中瞬间记录的修饰器，供攻击结束时查询。
    pub group_marks: Vec<ModifierId>,
    /// 死亡回调需要查询的状态。空表时跳过记录。
    pub death_marks: Vec<ModifierId>,
    breaks: [ModifierId; 7],
    bound: Arc<HashMap<Declaration<'a>, Option<ModifierId>>>,
    entries: Arc<[Entry<'a>]>,
    implants: Arc<ImplantBindings<'a>>,
}

impl<'a> ModifierIndex<'a> {
    /// 变身继承和原生增益补时都保留未分类的普通状态，排除持续伤害和击破。
    pub(super) fn inheritable_buff(&self, m: &crate::modifiers::ModifierInstance<'_>) -> bool {
        m.dot.is_none()
            && m.break_tick.is_none()
            && self[m.state.id]
                .status
                .is_none_or(|s| s.kind == StatusKind::Buff)
    }

    /// 合并动态注册的配置与七种击破状态。场景校验已排除同名冲突。
    pub fn new(rules: &'a Mechanics) -> Self {
        let mut entries = Vec::with_capacity(rules.modifier_definitions.len() + Element::ALL.len());
        let configured = rules.modifier_definitions.keys().map(String::as_str);
        for name in configured.chain(Element::ALL.map(effects::break_status_id)) {
            entries.push(Entry {
                name,
                definition: rules.modifier_definitions.get(name),
                status: rules.status_rules.get(name),
                other_dispellable: rules.other_status_dispellable.get(name).copied(),
                control_action: rules.control_actions.get(name),
                weaknesses: rules
                    .modifier_weaknesses
                    .get(name)
                    .map_or(&[], Vec::as_slice),
                share: rules.damage_shares.get(name).copied(),
                attack_share: rules.attack_damage_shares.get(name).copied(),
                team_share: rules.team_damage_shares.get(name).copied(),
                death_guard: rules.death_guards.get(name).copied(),
                heal_first: rules.heal_first_death_guards.contains(name),
                control_resist: rules.control_resists.contains(name),
                target_triggers: rules
                    .modifier_target_triggers
                    .get(name)
                    .map_or(&[], Vec::as_slice),
                snapshot_element: rules.modifier_damage_snapshots.get(name).copied(),
                triggers: rules.modifier_triggers.get(name).map_or(&[], Vec::as_slice),
                priority_triggers: rules
                    .priority_modifier_triggers
                    .get(name)
                    .map_or(&[], Vec::as_slice),
                priority_target_triggers: rules
                    .priority_modifier_target_triggers
                    .get(name)
                    .map_or(&[], Vec::as_slice),
            });
        }
        entries.sort_unstable_by_key(|entry| entry.name);
        let lookup = |name: &str| Self::lookup(&entries, name);
        let star = rules.finale.as_ref();
        Self {
            has_hit_healing: false,
            has_team_hp_conversion: false,
            has_slow_crit: false,
            target_attack_damage: false,
            group_marks: Vec::new(),
            death_marks: Vec::new(),
            bound: Arc::default(),
            implants: Arc::default(),
            promotion: star
                .and_then(|s| s.promotion.as_ref())
                .and_then(|r| lookup(&r.status)),
            designation: star
                .and_then(|s| s.designation.as_ref())
                .and_then(|r| lookup(&r.status)),
            emanator: rules
                .aha_moment
                .as_ref()
                .and_then(|m| m.emanator_status.as_deref())
                .and_then(lookup),
            breaks: Element::ALL
                .map(|e| lookup(effects::break_status_id(e)).expect("七种击破状态已登记")),
            entries: entries.into(),
        }
    }

    pub fn bind(
        &mut self,
        modifiers: &[(&'a str, bool)],
        implants: &[(&'a [String], u32, u32)],
    ) -> Result<(), String> {
        let mut bound = HashMap::with_capacity(modifiers.len());
        for &(name, required) in modifiers {
            let key = Self::lookup(&self.entries, name);
            if required && key.and_then(|id| self[id].definition).is_none() {
                return Err(format!("unknown modifier definition {name}"));
            }
            bound.insert(Declaration(name), key);
        }
        let mut groups = HashMap::with_capacity(implants.len());
        for &(names, missing, attached) in implants {
            let first = names.first().ok_or("empty weakness implant")?;
            if names.len() > Element::ALL.len() {
                return Err("too many weakness implant candidates".into());
            }
            let weight = missing.max(attached);
            if weight == 0 || weight.checked_mul(names.len() as u32).is_none() {
                return Err("invalid or overflowing weakness implant weights".into());
            }
            let mut seen = 0u8;
            let mut candidates = Vec::with_capacity(names.len());
            for name in names {
                let key = self.required(name)?;
                let entry = self[key];
                if entry.definition.is_none() {
                    return Err(format!("unknown modifier definition {name}"));
                }
                let &[element] = entry.weaknesses else {
                    return Err(format!("implant requires a single weakness for {name}"));
                };
                let bit = 1u8 << element as u8;
                if seen & bit != 0 {
                    return Err(format!("duplicate implant element for {name}"));
                }
                seen |= bit;
                candidates.push((bit, key));
            }
            groups.insert(Declaration(first.as_str()), candidates.into_boxed_slice());
        }
        self.implants = Arc::new(groups);
        self.bound = Arc::new(bound);
        Ok(())
    }

    /// 按建场时的声明取出各候选的属性位和修饰器编号。
    pub fn implant_candidates<'b>(
        &'b self,
        names: &'b [String],
    ) -> Result<&'b [(u8, ModifierId)], String> {
        names
            .first()
            .and_then(|first| self.implants.get(&Declaration(first)))
            .map(Box::as_ref)
            .ok_or_else(|| "unbound weakness implant".into())
    }

    /// 未注册的查询名称保持未命中，施加效果由调用方报告缺失定义。
    /// 声明优先取建场绑定结果，动态名称回退到按名称查找。已有本场 `ModifierId` 时，
    /// 直接用 `index[id]` 读取条目，或把编号交给状态簿。按元素查询击破状态用 `break_id`。
    pub fn resolve(&self, name: &str) -> Option<ModifierId> {
        self.bound
            .get(&Declaration(name))
            .copied()
            .unwrap_or_else(|| Self::lookup(&self.entries, name))
    }
    /// 建场和未绑定名称共用的二分查找。声明走 `resolve`，已有 `ModifierId` 时直接索引。
    fn lookup(entries: &[Entry<'_>], name: &str) -> Option<ModifierId> {
        entries
            .binary_search_by(|entry| entry.name.cmp(name))
            .ok()
            .map(ModifierId)
    }

    /// 把缺失名称转为错误。返回的 `ModifierId` 可能指向内置击破状态，普通写入还需要定义。
    /// 已有编号时直接传给 `add_modifier`，无需先取名称再查编号。
    pub fn required(&self, name: &str) -> Result<ModifierId, String> {
        self.resolve(name)
            .ok_or_else(|| format!("unknown modifier definition {name}"))
    }
    /// 仅用于场景校验通过的引用或内置击破状态。
    /// 已有 `ModifierId` 时直接复用。按元素取内置编号用 `break_id`。
    /// 名称未登记时会 panic，可选查询请用 `resolve`。
    pub fn known(&self, name: &str) -> ModifierId {
        self.resolve(name).expect("状态名称已经过场景校验")
    }

    pub fn break_id(&self, element: Element) -> ModifierId {
        self.breaks[element as usize]
    }

    /// 结果和观测共用状态名称和施加者的公开身份。
    pub fn snapshot(&self, state: ActiveModifier, ids: &PublicIds) -> ModifierState {
        ModifierState {
            id: self[state.id].name.to_owned(),
            source: ids.source(state.source),
            stacks: state.stacks,
            remaining_ticks: state.remaining_ticks,
        }
    }

    pub fn states(&self, book: &ModifierBook<'_>, ids: &PublicIds) -> Vec<ModifierState> {
        book.instances
            .iter()
            .map(|m| self.snapshot(m.state, ids))
            .collect()
    }
}

impl<'a> std::ops::Index<ModifierId> for ModifierIndex<'a> {
    type Output = Entry<'a>;

    fn index(&self, id: ModifierId) -> &Self::Output {
        &self.entries[id.0]
    }
}
