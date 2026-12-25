//! 场景和快照使用变量名，角色按持有者的本地编号访问变量或资源。
use super::ResourceId;
use crate::model::instances::{BoundVariable, VariableBinding};
use crate::model::performers::Counters;
use crate::model::{Mechanics, VariableKey};
use std::collections::BTreeMap;
use std::ops::Index;

type Named = BTreeMap<String, f64>;

/// 槽位绑定后保留键。清除变量时只移走数值，重新写入仍使用同一槽。
#[derive(Clone, Copy)]
struct PrivateValue {
    key: VariableKey,
    value: Option<f64>,
}

/// 每个名称的数值只存在于普通变量、私有槽或参演者计数器中的一处。
#[derive(Clone, Default)]
pub(in crate::engine) struct DynamicValues<'a> {
    // 分支借用场景布局，只复制密集槽中的数值。
    layout: &'a [VariableBinding],
    slots: Vec<Option<f64>>,
    named: Named,
    private: Vec<Option<PrivateValue>>,
    pub(in crate::engine) bound: Option<Counters>,
}

impl From<Named> for DynamicValues<'_> {
    fn from(named: Named) -> Self {
        Self {
            named,
            ..Self::default()
        }
    }
}

impl Index<ResourceId> for DynamicValues<'_> {
    type Output = f64;
    fn index(&self, id: ResourceId) -> &f64 {
        &self.bound.as_ref().expect("bound resource")[id]
    }
}

impl<'a> DynamicValues<'a> {
    /// 按实例移走已登记的场景初值。未提供初值的槽保持缺失，直到首次写入。
    pub(in crate::engine) fn for_owner(mechanics: &'a Mechanics, owner: &str) -> Self {
        let named = mechanics
            .dynamic_values
            .get(owner)
            .cloned()
            .unwrap_or_default();
        let mut values = Self::from(named);
        if let Some(layout) = mechanics.instances.variables.get(owner) {
            values.layout = layout;
            values.slots = layout
                .iter()
                .map(|row| values.named.remove(&row.name))
                .collect();
        }
        if let Some(keys) = mechanics.variable_keys.get(owner) {
            let len = keys.iter().map(|key| key.index() + 1).max().unwrap_or(0);
            values.private.resize(len, None);
            for &key in keys {
                values.private[key.index()] = Some(PrivateValue {
                    key,
                    value: values.named.remove(key.name()),
                });
            }
        }
        if values.named.is_empty() {
            values.named = Named::new();
        }
        values
    }

    fn named_slot(&self, name: &str) -> Option<usize> {
        self.layout.iter().position(|row| row.name == name)
    }

    pub(in crate::engine) fn binding(
        &self,
        key: BoundVariable,
    ) -> Result<&'a VariableBinding, String> {
        self.layout
            .get(key.slot)
            .filter(|row| row.key == key)
            .ok_or_else(|| format!("unbound variable {key:?}"))
    }

    pub(in crate::engine) fn read_bound(&self, key: BoundVariable) -> Result<f64, String> {
        let row = self.binding(key)?;
        self.slots[row.key.slot].ok_or_else(|| format!("missing variable {}", row.name))
    }

    pub(in crate::engine) fn write_bound(
        &mut self,
        key: BoundVariable,
        value: f64,
    ) -> Result<(), String> {
        let row = self.binding(key)?;
        self.slots[row.key.slot] = Some(value);
        Ok(())
    }

    /// 旧名称与表达式通过持有者的布局查找同一槽位。
    fn private_key(&self, name: &str) -> Option<VariableKey> {
        self.private
            .iter()
            .flatten()
            .find(|slot| slot.key.name() == name)
            .map(|slot| slot.key)
    }

    /// 先按编号定位，再核对名称。跨人读取或旧场景缺少布局时按目标的名称解析。
    pub(in crate::engine) fn get_key(&self, key: VariableKey) -> Option<&f64> {
        match self.private.get(key.index()).and_then(Option::as_ref) {
            Some(slot) if slot.key == key => slot.value.as_ref(),
            _ => self.get(key.name()),
        }
    }

    /// 更新已存在的私有变量。缺失时保留空槽，且不执行更新函数。
    pub(in crate::engine) fn update_key(
        &mut self,
        key: VariableKey,
        change: impl FnOnce(f64) -> f64,
    ) -> Option<()> {
        match self.private.get_mut(key.index()).and_then(Option::as_mut) {
            Some(slot) if slot.key == key => {
                let value = slot.value.as_mut()?;
                *value = change(*value);
                Some(())
            }
            _ => self.update(key.name(), change),
        }
    }

    /// 直接写入持有者登记的槽。目标使用不同布局时沿用原名，避免覆盖同号异名变量。
    pub(in crate::engine) fn insert_key(&mut self, key: VariableKey, value: f64) {
        match self.private.get_mut(key.index()).and_then(Option::as_mut) {
            Some(slot) if slot.key == key => slot.value = Some(value),
            _ => self.insert(key.into(), value),
        }
    }

    /// 先在待绑定的计数器中填入初值，全部校验成功后再移走原值。
    /// 缺失、重名或与私有槽冲突时，持有者的状态保持原样。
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
        for (id, &key) in (0..=u8::MAX).zip(keys) {
            if keys[..usize::from(id)].contains(&key) {
                return Err(format!("duplicate performer counter {owner:?}/{key}"));
            }
            if self.named_slot(key).is_some() || self.private_key(key).is_some() {
                return Err(format!("conflicting private variable {owner:?}/{key}"));
            }
            state[ResourceId::new(id)] = *self
                .named
                .get(key)
                .ok_or_else(|| format!("missing performer counter {owner:?}/{key}"))?;
        }
        for &key in keys {
            self.named.remove(key);
        }
        if self.named.is_empty() {
            self.named = Named::new();
        }
        self.bound = Some(state);
        Ok(())
    }

    pub(in crate::engine) fn resolve(&self, key: &str) -> Option<ResourceId> {
        ResourceId::resolve(self.bound.as_ref()?.keys(), key)
    }

    pub(in crate::engine) fn name(&self, id: ResourceId) -> &'static str {
        self.bound.as_ref().expect("bound resource").keys()[id.index()]
    }

    pub(in crate::engine) fn replace(&mut self, id: ResourceId, value: f64) -> f64 {
        let state = self.bound.as_mut().expect("bound resource");
        std::mem::replace(&mut state[id], value)
    }

    pub(in crate::engine) fn get(&self, key: &str) -> Option<&f64> {
        if let Some(id) = self.private_key(key) {
            return self.get_key(id);
        }
        if let Some(i) = self.named_slot(key) {
            return self.slots[i].as_ref();
        }
        match self.resolve(key) {
            Some(id) => Some(&self[id]),
            None => self.named.get(key),
        }
    }

    pub(in crate::engine) fn update(
        &mut self,
        key: &str,
        change: impl FnOnce(f64) -> f64,
    ) -> Option<()> {
        if let Some(id) = self.private_key(key) {
            return self.update_key(id, change);
        }
        if let Some(i) = self.named_slot(key) {
            let value = self.slots[i].as_mut()?;
            *value = change(*value);
            return Some(());
        }
        if let Some(id) = self.resolve(key) {
            self.replace(id, change(self[id]));
        } else {
            let slot = self.named.get_mut(key)?;
            *slot = change(*slot);
        }
        Some(())
    }

    pub(in crate::engine) fn insert(&mut self, key: String, value: f64) {
        if let Some(id) = self.private_key(&key) {
            self.insert_key(id, value);
        } else if let Some(i) = self.named_slot(&key) {
            self.slots[i] = Some(value);
        } else if let Some(id) = self.resolve(&key) {
            self.replace(id, value);
        } else {
            self.named.insert(key, value);
        }
    }

    pub(in crate::engine) fn remove(&mut self, key: &str) {
        if let Some(i) = self.named_slot(key) {
            self.slots[i] = None;
        } else if let Some(slot) = self
            .private
            .iter_mut()
            .flatten()
            .find(|s| s.key.name() == key)
        {
            slot.value = None;
        } else {
            self.named.remove(key);
        }
    }

    fn project(&self, out: &mut Named) {
        for (row, value) in self.layout.iter().zip(&self.slots) {
            if let Some(v) = value {
                out.insert(row.name.clone(), *v);
            }
        }
        for slot in self.private.iter().flatten() {
            if let Some(value) = slot.value {
                out.insert(slot.key.into(), value);
            }
        }
        let Some(state) = &self.bound else { return };
        for (id, &key) in (0..=u8::MAX).zip(state.keys()) {
            out.insert(key.to_owned(), state[ResourceId::new(id)]);
        }
    }

    /// 更新观测时复用已有字符串。键集合改变时重建快照。
    pub(super) fn snapshot(&self, out: &mut Named) {
        if out.is_empty()
            && self.named.is_empty()
            && self.bound.is_none()
            && self.private.is_empty()
            && self.slots.is_empty()
        {
            return;
        }
        if self.bound.is_some() || !self.private.is_empty() || !self.slots.is_empty() {
            let fixed = self.bound.as_ref().map_or(0, |state| state.keys().len());
            let visible = self.slots.iter().flatten().count()
                + self
                    .private
                    .iter()
                    .flatten()
                    .filter(|s| s.value.is_some())
                    .count();
            if out.len() == self.named.len() + fixed + visible
                && out.iter_mut().all(|(key, value)| {
                    self.get(key).is_some_and(|current| {
                        *value = *current;
                        true
                    })
                })
            {
                return;
            }
            out.clone_from(&self.named);
            self.project(out);
        } else if out.len() == self.named.len() && out.keys().eq(self.named.keys()) {
            for (old, current) in out.values_mut().zip(self.named.values()) {
                *old = *current;
            }
        } else {
            out.clone_from(&self.named);
        }
    }

    pub(in crate::engine) fn into_map(mut self) -> Named {
        let mut out = std::mem::take(&mut self.named);
        self.project(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_counters_keep_local_order_and_clone_independently() {
        let mut values = DynamicValues::from(Named::from([
            ("late".into(), 1.25),
            ("early".into(), -0.),
            ("ordinary".into(), 3.),
        ]));
        values
            .bind("actor", Counters::new(&["late", "early"]))
            .unwrap();
        let first = ResourceId::new(0);
        assert_eq!(values[first], 1.25);
        assert_eq!(values.resolve("early"), Some(ResourceId::new(1)));
        assert!(values[ResourceId::new(1)].is_sign_negative());
        let mut branch = values.clone();
        assert_eq!(branch.replace(first, 0.5), 1.25);
        let mut snapshot = Named::new();
        values.snapshot(&mut snapshot);
        assert_eq!(snapshot["late"], 1.25);
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot["late"], 0.5);
        assert_eq!(snapshot["ordinary"], 3.);
        assert_eq!(snapshot, branch.into_map());
        assert!(values
            .bind("actor", Counters::new(&["early", "late"]))
            .is_err());
    }

    #[test]
    fn local_slots_and_legacy_names_share_one_value_across_forks() {
        use crate::model::{Mechanics, VariableKey};
        let key = VariableKey::new(2, "hero/count");
        let other = VariableKey::new(2, "ally/count");
        let mut rules = Mechanics::default();
        for (owner, k) in [("hero", key), ("ally", other)] {
            rules.variable_keys.insert(owner.into(), vec![k]);
            rules.dynamic_values.insert(
                owner.into(),
                Named::from([(k.into(), 0.), ("legacy".into(), 4.)]),
            );
        }
        let mut hero = DynamicValues::for_owner(&rules, "hero");
        let ally = DynamicValues::for_owner(&rules, "ally");
        assert_eq!(ally.get_key(key), None);
        assert_eq!(hero.get_key(other), None);
        hero.update("hero/count", |v| v + 1.).unwrap();
        assert_eq!(hero.get_key(key), Some(&1.));
        let mut branch = hero.clone();
        branch.update_key(key, |v| v + 2.).unwrap();
        assert_eq!(branch.get("hero/count"), Some(&3.));
        let mut snapshot = Named::new();
        hero.snapshot(&mut snapshot);
        assert_eq!(snapshot["hero/count"], 1.);
        branch.remove(key.name());
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot, Named::from([("legacy".into(), 4.)]));
        assert!(branch.update_key(key, |_| unreachable!()).is_none());
        branch.insert(key.into(), 0.);
        assert_eq!(branch.get_key(key), Some(&0.));
        branch.snapshot(&mut snapshot);
        assert_eq!(snapshot, branch.into_map());
        assert_eq!(hero.into_map()["hero/count"], 1.);
        assert_eq!(ally.into_map()["ally/count"], 0.);
    }

    #[test]
    fn rejected_counter_layout_keeps_original_values() {
        let original = Named::from([("x".into(), 1.), ("y".into(), 2.)]);
        for keys in [&["x", "x"][..], &["x", "missing"][..]] {
            let mut v = DynamicValues::from(original.clone());
            assert!(v.bind("a", Counters::new(keys)).is_err());
            assert_eq!(v.into_map(), original);
        }
    }
}
