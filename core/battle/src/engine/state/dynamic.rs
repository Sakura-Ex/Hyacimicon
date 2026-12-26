//! 场景和快照共用数字键。角色通过持有者的本地编号访问私有槽或参演者资源。
use super::ResourceId;
use crate::model::performers::Counters;
use crate::model::Mechanics;
use crate::variables::{ValueKey, VariableId, VariableLayout};
use std::collections::BTreeMap;
use std::ops::Index;

type ValueMap = BTreeMap<ValueKey, f64>;

/// 外层 Option 区分未登记的槽。清除已登记的变量时只移走数值。
#[derive(Clone, Copy)]
struct PrivateValue {
    value: Option<f64>,
}

/// 每个数字键的数值只存在于普通变量、私有槽或参演者计数器中的一处。
#[derive(Clone, Default)]
pub(in crate::engine) struct DynamicValues {
    named: ValueMap,
    layout: Option<VariableLayout>,
    private: Vec<Option<PrivateValue>>,
    pub(in crate::engine) bound: Option<Counters>,
}

impl From<ValueMap> for DynamicValues {
    fn from(named: ValueMap) -> Self {
        Self {
            named,
            ..Self::default()
        }
    }
}

impl Index<ResourceId> for DynamicValues {
    type Output = f64;
    fn index(&self, id: ResourceId) -> &f64 {
        &self.bound.as_ref().expect("bound resource")[id]
    }
}

impl DynamicValues {
    /// 按编号装入已登记的初值。场景与分支共享布局，数值随运行状态独立复制。
    pub(in crate::engine) fn for_owner(mechanics: &Mechanics, owner: &str) -> Self {
        let initial = mechanics.dynamic_values.get(owner);
        let Some(layout) = mechanics.variable_keys.get(owner) else {
            return Self::from(initial.cloned().unwrap_or_default());
        };
        let mut values = Self {
            private: (0..layout.len())
                .map(|index| layout.key(index).map(|_| PrivateValue { value: None }))
                .collect(),
            layout: Some(layout.clone()),
            ..Self::default()
        };
        if let Some(initial) = initial {
            for (key, &value) in initial {
                if let Some(id) = values.private_id(key) {
                    values.private[id.index()] = Some(PrivateValue { value: Some(value) });
                } else {
                    values.named.insert(key.clone(), value);
                }
            }
        }
        values
    }

    /// 按数字键定位已登记的槽，动态读写与宏读写共用同一份数值。
    fn private_id(&self, key: &ValueKey) -> Option<VariableId> {
        self.layout.as_ref()?.id(key)
    }

    fn unknown(id: VariableId) -> String {
        format!("unregistered local variable {}", id.index())
    }

    /// 从当前持有者的布局借用数字键，供计时器和余额规则核对。清空数值后仍可取键。
    pub(in crate::engine) fn local_key(&self, id: VariableId) -> Result<&ValueKey, String> {
        self.layout
            .as_ref()
            .and_then(|layout| layout.key(id.index()))
            .ok_or_else(|| Self::unknown(id))
    }

    /// 按编号读取。已登记的空槽返回 None，未登记的编号报错。
    pub(in crate::engine) fn get_local(&self, id: VariableId) -> Result<Option<f64>, String> {
        self.private
            .get(id.index())
            .and_then(Option::as_ref)
            .map(|slot| slot.value)
            .ok_or_else(|| Self::unknown(id))
    }

    /// 直接更新本持有者的已登记槽，允许恢复暂时清除的值。
    pub(in crate::engine) fn set_local(
        &mut self,
        id: VariableId,
        value: f64,
    ) -> Result<(), String> {
        let slot = self
            .private
            .get_mut(id.index())
            .and_then(Option::as_mut)
            .ok_or_else(|| Self::unknown(id))?;
        slot.value = Some(value);
        Ok(())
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
                .named
                .get(key)
                .ok_or_else(|| format!("missing performer counter {owner:?}/{key}"))?;
            state[ResourceId::new(id)] = value;
        }
        for key in state.keys() {
            self.named.remove(key);
        }
        if self.named.is_empty() {
            self.named = ValueMap::new();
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
        if let Some(id) = self.private_id(key) {
            return self.private[id.index()].as_ref()?.value.as_ref();
        }
        match self.resolve(key) {
            Some(id) => Some(&self[id]),
            None => self.named.get(key),
        }
    }

    pub(in crate::engine) fn update(
        &mut self,
        key: &ValueKey,
        change: impl FnOnce(f64) -> f64,
    ) -> Option<()> {
        if let Some(id) = self.private_id(key) {
            let value = self.private[id.index()].as_mut()?.value.as_mut()?;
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

    pub(in crate::engine) fn insert(&mut self, key: ValueKey, value: f64) {
        if let Some(id) = self.private_id(&key) {
            self.private[id.index()] = Some(PrivateValue { value: Some(value) });
        } else if let Some(id) = self.resolve(&key) {
            self.replace(id, value);
        } else {
            self.named.insert(key, value);
        }
    }

    pub(in crate::engine) fn remove(&mut self, key: &ValueKey) {
        if let Some(id) = self.private_id(key) {
            self.private[id.index()] = Some(PrivateValue { value: None });
        } else {
            self.named.remove(key);
        }
    }

    fn project(
        layout: Option<&VariableLayout>,
        private: &[Option<PrivateValue>],
        bound: Option<&Counters>,
        out: &mut ValueMap,
    ) {
        if let Some(layout) = layout {
            for (index, slot) in private.iter().enumerate() {
                if let Some(PrivateValue { value: Some(value) }) = slot {
                    out.insert(
                        layout.key(index).expect("registered variable").clone(),
                        *value,
                    );
                }
            }
        }
        let Some(state) = bound else { return };
        for (id, key) in (0..=u8::MAX).zip(state.keys()) {
            out.insert(key.clone(), state[ResourceId::new(id)]);
        }
    }

    /// 键集合相同时原地更新快照中的数值。新增或清除变量时重新收集可见键。
    pub(super) fn snapshot(&self, out: &mut ValueMap) {
        if out.is_empty()
            && self.named.is_empty()
            && self.bound.is_none()
            && self.private.is_empty()
        {
            return;
        }
        if self.bound.is_some() || !self.private.is_empty() {
            let fixed = self.bound.as_ref().map_or(0, |state| state.keys().len());
            let visible = self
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
            Self::project(
                self.layout.as_ref(),
                &self.private,
                self.bound.as_ref(),
                out,
            );
        } else if out.len() == self.named.len() && out.keys().eq(self.named.keys()) {
            for (old, current) in out.values_mut().zip(self.named.values()) {
                *old = *current;
            }
        } else {
            out.clone_from(&self.named);
        }
    }

    pub(in crate::engine) fn into_map(mut self) -> ValueMap {
        Self::project(
            self.layout.as_ref(),
            &self.private,
            self.bound.as_ref(),
            &mut self.named,
        );
        self.named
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
        assert_eq!(hero.local_key(id).unwrap(), &hero_key);
        assert_eq!(ally.local_key(id).unwrap(), &ally_key);
        assert!(hero.local_key(VariableId::new(1)).is_err());
        assert_eq!(ally.get(&hero_key), None);
        assert_eq!(hero.get(&ally_key), None);
        hero.update(&hero_key, |v| v + 1.).unwrap();
        assert_eq!(hero.get_local(id).unwrap(), Some(1.));
        let mut branch = hero.clone();
        branch.set_local(id, 3.).unwrap();
        assert_eq!(branch.get(&hero_key), Some(&3.));
        let mut snapshot = ValueMap::new();
        hero.snapshot(&mut snapshot);
        assert_eq!(snapshot[&hero_key], 1.);
        branch.remove(&hero_key);
        assert_eq!(branch.local_key(id).unwrap(), &hero_key);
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
    fn rejected_counter_layout_keeps_original_values() {
        let original = ValueMap::from([("x".into(), 1.), ("y".into(), 2.)]);
        for keys in [&["x", "x"][..], &["x", "missing"][..]] {
            let mut v = DynamicValues::from(original.clone());
            assert!(v.bind("a", Counters::new(keys)).is_err());
            assert_eq!(v.into_map(), original);
        }
    }
}
