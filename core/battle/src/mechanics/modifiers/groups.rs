//! 互斥组只在装配期间分配，战斗中的状态与条件共享同一个数字编号。

use super::StackMode;
use crate::model::Mechanics;
use std::collections::{BTreeMap, BTreeSet};

/// 一次场景装配使用一个注册表，供角色、光锥和装备共同借用。
///
/// `K` 由装配层定义。建议用包含模块和效果编号的枚举或元组。
/// 需要跨来源互斥时各来源传入相同的键。将返回值同时传给
/// [StackMode::ReplaceGroup] 和对应的状态组条件，装配结束后即可丢弃注册表。
///
/// ```
/// use battle_core::{model::Mechanics, modifiers::ModifierGroups};
/// let mut groups = ModifierGroups::new(&Mechanics::default());
/// let first = groups.register((1, 42))?;
/// assert_eq!(first, groups.register((1, 42))?);
/// assert_ne!(first, groups.register((2, 42))?);
/// # Ok::<(), String>(())
/// ```
pub struct ModifierGroups<K> {
    reserved: BTreeSet<u32>,
    assigned: BTreeMap<K, u32>,
    next: Option<u32>,
}

impl<K: Ord> ModifierGroups<K> {
    /// 预留已有定义占用的互斥组。后续新组统一通过此注册表分配。
    pub fn new(mechanics: &Mechanics) -> Self {
        let reserved = mechanics
            .modifier_definitions
            .values()
            .filter_map(|d| {
                if let StackMode::ReplaceGroup(group) = d.stack_mode {
                    Some(group)
                } else {
                    None
                }
            })
            .collect();
        Self {
            reserved,
            assigned: BTreeMap::new(),
            next: Some(0),
        }
    }

    /// 重复注册返回先前分配的编号。全部编号耗尽时新键返回错误。
    pub fn register(&mut self, key: K) -> Result<u32, String> {
        use std::collections::btree_map::Entry;
        match self.assigned.entry(key) {
            Entry::Occupied(entry) => Ok(*entry.get()),
            Entry::Vacant(entry) => loop {
                let id = self.next.ok_or("modifier group IDs exhausted")?;
                self.next = id.checked_add(1);
                if !self.reserved.contains(&id) {
                    entry.insert(id);
                    return Ok(id);
                }
            },
        }
    }
}
