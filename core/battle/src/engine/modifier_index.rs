//! 战斗初始化时统一编号配置状态和击破状态。效果及表达式按输入名称解析一次，
//! 后续逐实例匹配、关联规则查询和清理均使用本场编号。
use super::*;
use crate::modifiers::{ActiveModifier, ModifierDefinition, ModifierState};
use std::sync::Arc;

/// 同名状态共用一份规则。击破状态的定义由元素结算提供。
#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub name: &'a str,
    pub definition: Option<&'a ModifierDefinition>,
    pub status: Option<&'a StatusRule>,
    pub weaknesses: &'a [Element],
    pub share: Option<f64>,
    pub team_share: Option<Option<f64>>,
    pub death_guard: Option<f64>,
    pub heal_first: bool,
    pub control_resist: bool,
}

/// 各分支共享按名称排序的只读切片。下标即编号，无须为反查再建一张表。
#[derive(Clone)]
pub(super) struct ModifierIndex<'a> {
    entries: Arc<[Entry<'a>]>,
}

impl<'a> ModifierIndex<'a> {
    /// 合并动态注册的配置与七种击破状态。场景校验已排除同名冲突。
    pub fn new(rules: &'a Mechanics) -> Self {
        let mut entries = Vec::with_capacity(rules.modifier_definitions.len() + Element::ALL.len());
        let configured = rules.modifier_definitions.keys().map(String::as_str);
        for name in configured.chain(Element::ALL.map(effects::break_status_id)) {
            entries.push(Entry {
                name,
                definition: rules.modifier_definitions.get(name),
                status: rules.status_rules.get(name),
                weaknesses: rules
                    .modifier_weaknesses
                    .get(name)
                    .map_or(&[], Vec::as_slice),
                share: rules.damage_shares.get(name).copied(),
                team_share: rules.team_damage_shares.get(name).copied(),
                death_guard: rules.death_guards.get(name).copied(),
                heal_first: rules.heal_first_death_guards.contains(name),
                control_resist: rules.control_resists.contains(name),
            });
        }
        entries.sort_unstable_by_key(|entry| entry.name);
        Self {
            entries: entries.into(),
        }
    }

    /// 未注册的查询名称保持未命中，施加效果由调用方报告缺失定义。
    pub fn resolve(&self, name: &str) -> Option<ModifierId> {
        self.entries
            .binary_search_by(|entry| entry.name.cmp(name))
            .ok()
            .map(ModifierId)
    }

    /// 仅用于场景校验通过的引用或内置击破状态。
    pub fn known(&self, name: &str) -> ModifierId {
        self.resolve(name).expect("状态名称已经过场景校验")
    }

    pub fn has(&self, book: &ModifierBook<'_>, name: &str) -> bool {
        self.resolve(name).is_some_and(|id| book.contains(id))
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
