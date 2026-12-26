//! 每个持有者有独立的数值槽。显式变量占据布局声明的位置，其他字段从末尾追加。
//! 键只负责从外部字段定位槽和输出结果。已绑定的效果、余额、计时条直接使用槽。

use super::ResourceId;
use crate::model::performers::Counters;
use crate::model::Mechanics;
use crate::variables::{ValueKey, VariableId, VariableLayout};
use std::{collections::BTreeMap, ops::Index, sync::Arc};

type ValueMap = BTreeMap<ValueKey, f64>;

/// 本持有者内的运行时地址。表内追加字段或清除数值均不会移动已有槽。
/// 与角色公开的 VariableId 分开，以免无效的显式编号意外读到动态追加的字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) struct ValueSlot(usize);

#[derive(Clone, Default)]
pub(in crate::engine) struct DynamicValues {
    layout: Option<VariableLayout>,
    extra: Option<Arc<BTreeMap<ValueKey, ValueSlot>>>,
    slots: Vec<Option<f64>>,
    pub(in crate::engine) bound: Option<Counters>,
}

#[cfg(test)]
impl From<ValueMap> for DynamicValues {
    fn from(map: ValueMap) -> Self {
        let mut values = Self::default();
        for (key, value) in map {
            values.insert(key, value);
        }
        values
    }
}

impl Index<ResourceId> for DynamicValues {
    type Output = f64;
    fn index(&self, id: ResourceId) -> &f64 {
        &self.bound.as_ref().expect("bound resource")[id]
    }
}

impl DynamicValues {
    pub(in crate::engine) fn for_owner(mechanics: &Mechanics, owner: &str) -> Self {
        let layout = mechanics.variable_keys.get(owner).cloned();
        let mut values = Self {
            slots: vec![None; layout.as_ref().map_or(0, VariableLayout::len)],
            layout,
            ..Self::default()
        };
        if let Some(initial) = mechanics.dynamic_values.get(owner) {
            for (key, &value) in initial {
                let slot = values.reserve(key);
                values.write(slot, value);
            }
        }
        values
    }

    fn private_id(&self, key: &ValueKey) -> Option<VariableId> {
        self.layout.as_ref()?.id(key)
    }

    pub(in crate::engine) fn slot(&self, key: &ValueKey) -> Option<ValueSlot> {
        self.private_id(key)
            .map(|id| ValueSlot(id.index()))
            .or_else(|| self.extra.as_ref()?.get(key).copied())
    }

    /// 仅供普通字段使用。参演者计数器在建场时转交给 Counters。
    pub(in crate::engine) fn reserve(&mut self, key: &ValueKey) -> ValueSlot {
        if let Some(slot) = self.slot(key) {
            return slot;
        }
        debug_assert!(self.resolve(key).is_none());
        let slot = ValueSlot(self.slots.len());
        self.slots.push(None);
        Arc::make_mut(self.extra.get_or_insert_with(Arc::default)).insert(key.clone(), slot);
        slot
    }

    pub(in crate::engine) fn local_slot(&self, id: VariableId) -> Result<ValueSlot, String> {
        self.layout
            .as_ref()
            .and_then(|l| l.key(id.index()))
            .map(|_| ValueSlot(id.index()))
            .ok_or_else(|| format!("unregistered local variable {}", id.index()))
    }

    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) fn slot_key(&self, slot: ValueSlot) -> &ValueKey {
        self.layout
            .as_ref()
            .and_then(|l| l.key(slot.0))
            .or_else(|| {
                self.extra
                    .as_ref()?
                    .iter()
                    .find_map(|(key, &id)| (slot == id).then_some(key))
            })
            .expect("registered value slot")
    }

    pub(in crate::engine) fn get_local(&self, id: VariableId) -> Result<Option<f64>, String> {
        Ok(self.read(self.local_slot(id)?))
    }

    pub(in crate::engine) fn read(&self, slot: ValueSlot) -> Option<f64> {
        self.slots[slot.0]
    }
    pub(in crate::engine) fn write(&mut self, slot: ValueSlot, value: f64) {
        self.slots[slot.0] = Some(value);
    }

    /// 先在待绑定的计数器中填入初值，全部校验成功后再移走原值。
    /// 初值缺失、键重复或与私有槽冲突时，持有者的状态保持原样。
    pub(in crate::engine) fn bind(
        &mut self,
        owner: &str,
        mut state: Counters,
    ) -> Result<(), String> {
        let keys = state.keys();
        if let Some(previous) = &self.bound {
            return if previous.keys() == keys {
                Ok(())
            } else {
                Err(format!("conflicting performer counters {owner:?}"))
            };
        }
        if keys.len() > usize::from(u8::MAX) + 1 {
            return Err(format!("too many performer counters {owner:?}"));
        }
        for id in (0..=u8::MAX).take(keys.len()) {
            let index = usize::from(id);
            let key = &state.keys()[index];
            if state.keys()[..index].contains(key) {
                return Err(format!("duplicate performer counter {owner:?}/{key}"));
            }
            if self.private_id(key).is_some() {
                return Err(format!("conflicting private variable {owner:?}/{key}"));
            }
            let value = *self
                .get(key)
                .ok_or_else(|| format!("missing performer counter {owner:?}/{key}"))?;
            state[ResourceId::new(id)] = value;
        }
        if let Some(extra) = self.extra.as_mut() {
            for key in state.keys() {
                if let Some(slot) = Arc::make_mut(extra).remove(key) {
                    self.slots[slot.0] = None;
                }
            }
        }
        self.bound = Some(state);
        Ok(())
    }

    pub(in crate::engine) fn resolve(&self, key: &ValueKey) -> Option<ResourceId> {
        ResourceId::resolve(self.bound.as_ref()?.keys(), key)
    }

    /// 资源编号对应的共享键，用于匹配奖励动作的事件来源。
    pub(in crate::engine) fn resource_key(&self, id: ResourceId) -> &ValueKey {
        self.bound.as_ref().expect("bound resource").key(id)
    }

    pub(in crate::engine) fn replace(&mut self, id: ResourceId, value: f64) -> f64 {
        let state = self.bound.as_mut().expect("bound resource");
        std::mem::replace(&mut state[id], value)
    }

    pub(in crate::engine) fn get(&self, key: &ValueKey) -> Option<&f64> {
        match self.resolve(key) {
            Some(id) => Some(&self[id]),
            None => self.slots[self.slot(key)?.0].as_ref(),
        }
    }
    pub(in crate::engine) fn update(
        &mut self,
        key: &ValueKey,
        change: impl FnOnce(f64) -> f64,
    ) -> Option<()> {
        if let Some(id) = self.resolve(key) {
            self.replace(id, change(self[id]));
        } else {
            let slot = self.slot(key)?;
            self.write(slot, change(self.read(slot)?));
        }
        Some(())
    }
    pub(in crate::engine) fn insert(&mut self, key: ValueKey, value: f64) {
        if let Some(id) = self.resolve(&key) {
            self.replace(id, value);
        } else {
            let slot = self.reserve(&key);
            self.write(slot, value);
        }
    }
    pub(in crate::engine) fn remove(&mut self, key: &ValueKey) {
        if let Some(slot) = self.slot(key) {
            self.slots[slot.0] = None;
        }
    }

    /// 快照复用已有条目，字段被清除后同步移除旧值。分支间只共享字段索引。
    pub(super) fn snapshot(&self, out: &mut ValueMap) {
        let mut count = 0;
        let mut put = |key: &ValueKey, value: f64| {
            if let Some(old) = out.get_mut(key) {
                *old = value;
            } else {
                out.insert(key.clone(), value);
            }
            count += 1;
        };
        if let Some(layout) = &self.layout {
            for (i, &entry) in self.slots.iter().take(layout.len()).enumerate() {
                if let Some(value) = entry {
                    put(layout.key(i).expect("registered variable"), value);
                }
            }
        }
        if let Some(extra) = &self.extra {
            for (key, &slot) in extra.iter() {
                if let Some(value) = self.read(slot) {
                    put(key, value);
                }
            }
        }
        if let Some(bound) = &self.bound {
            for (i, key) in (0..=u8::MAX).zip(bound.keys()) {
                put(key, bound[ResourceId::new(i)]);
            }
        }
        if out.len() != count {
            out.retain(|key, _| self.get(key).is_some());
        }
    }
    pub(in crate::engine) fn into_map(self) -> ValueMap {
        let mut values = ValueMap::new();
        self.snapshot(&mut values);
        values
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_counters_keep_local_order_and_clone_independently() {
        let late = ValueKey::from("late");
        let early = ValueKey::from("early");
        let ordinary = ValueKey::from("ordinary");
        let mut values = DynamicValues::from(ValueMap::from([
            (late.clone(), 1.25),
            (early.clone(), -0.),
            (ordinary.clone(), 3.),
        ]));
        values
            .bind("actor", Counters::new(&["late", "early"]))
            .unwrap();
        let first = ResourceId::new(0);
        assert_eq!(values[first], 1.25);
        assert_eq!(values.resolve(&early), Some(ResourceId::new(1)));
        assert!(values[ResourceId::new(1)].is_sign_negative());
        let mut branch = values.clone();
        assert_eq!(branch.replace(first, 0.5), 1.25);
        let mut snapshot = ValueMap::new();
        values.snapshot(&mut snapshot);
        assert_eq!(snapshot[&late], 1.25);
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot[&late], 0.5);
        assert_eq!(snapshot[&ordinary], 3.);
        assert_eq!(snapshot, branch.into_map());
        assert!(values
            .bind("actor", Counters::new(&["early", "late"]))
            .is_err());
    }

    #[test]
    fn local_slots_and_value_keys_share_one_value_across_forks() {
        use crate::model::{Mechanics, VariableKey};
        let key = VariableKey::new(2, "hero/count");
        let other = VariableKey::new(2, "ally/count");
        let mut rules = Mechanics::default();
        for (owner, k) in [("hero", key), ("ally", other)] {
            rules.register_variable_key(owner, k).unwrap();
            rules.dynamic_values.insert(
                owner.into(),
                ValueMap::from([(k.into(), 0.), ("legacy".into(), 4.)]),
            );
        }
        let mut hero = DynamicValues::for_owner(&rules, "hero");
        let ally = DynamicValues::for_owner(&rules, "ally");
        let id = crate::variables::VariableId::new(2);
        let hero_key = ValueKey::from(key);
        let ally_key = ValueKey::from(other);
        assert_eq!(hero.local_slot(id).unwrap(), hero.slot(&hero_key).unwrap());
        assert_eq!(ally.local_slot(id).unwrap(), ally.slot(&ally_key).unwrap());
        assert!(hero.local_slot(VariableId::new(1)).is_err());
        assert_eq!(ally.get(&hero_key), None);
        assert_eq!(hero.get(&ally_key), None);
        hero.update(&hero_key, |v| v + 1.).unwrap();
        assert_eq!(hero.get_local(id).unwrap(), Some(1.));
        let mut branch = hero.clone();
        branch.write(branch.local_slot(id).unwrap(), 3.);
        assert_eq!(branch.get(&hero_key), Some(&3.));
        let mut snapshot = ValueMap::new();
        hero.snapshot(&mut snapshot);
        assert_eq!(snapshot[&hero_key], 1.);
        branch.remove(&hero_key);
        assert_eq!(
            branch.local_slot(id).unwrap(),
            branch.slot(&hero_key).unwrap()
        );
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot, ValueMap::from([("legacy".into(), 4.)]));
        assert!(branch.update(&hero_key, |_| unreachable!()).is_none());
        branch.insert(hero_key.clone(), 0.);
        assert_eq!(branch.get_local(id).unwrap(), Some(0.));
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot, branch.into_map());
        assert_eq!(hero.into_map()[&hero_key], 1.);
        assert_eq!(ally.into_map()[&ally_key], 0.);
    }

    #[test]
    fn appended_slots_are_stable_private_to_the_fork_and_not_public_ids() {
        let mut original = DynamicValues::default();
        let timer = ValueKey::from("timer");
        let slot = original.reserve(&timer);
        original.write(slot, 4.);
        let mut branch = original.clone();
        branch.insert("other".into(), 10.);
        branch.remove(&timer);
        assert_eq!(branch.reserve(&timer), slot);
        assert!(branch.get_local(VariableId::new(0)).is_err());
        branch.write(slot, 1.);
        assert_eq!(original.read(slot), Some(4.));
        assert_eq!(branch.get(&timer), Some(&1.));
        assert_eq!(original.get(&"other".into()), None);
        let mut out = branch.into_map();
        original.snapshot(&mut out);
        assert_eq!(out, ValueMap::from([(timer, 4.)]));
    }

    #[test]
    fn rejected_counter_layout_keeps_original_values() {
        let original = ValueMap::from([("x".into(), 1.), ("y".into(), 2.)]);
        for keys in [&["x", "x"][..], &["x", "missing"][..]] {
            let mut v = DynamicValues::from(original.clone());
            assert!(v.bind("a", Counters::new(keys)).is_err());
            assert_eq!(v.into_map(), original);
        }
    }
}
