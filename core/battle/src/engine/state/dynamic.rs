//! 场景和快照使用变量名，参演实例按本地编号访问资源。
use super::ResourceId;
use crate::characters::elation::runtime::Counters;
use std::collections::BTreeMap;
use std::ops::Index;

type Named = BTreeMap<String, f64>;

/// 只有登记资源的参演者分配角色状态。分支共享静态名称，独立复制数值。
#[derive(Clone, Default)]
pub(in crate::engine) struct DynamicValues {
    named: Named,
    pub(in crate::engine) bound: Option<Box<Counters>>,
}

impl From<Named> for DynamicValues {
    fn from(named: Named) -> Self {
        Self { named, bound: None }
    }
}

impl Index<ResourceId> for DynamicValues {
    type Output = f64;
    fn index(&self, id: ResourceId) -> &f64 {
        self.bound.as_ref().expect("bound resource").get(id)
    }
}

impl DynamicValues {
    /// 逐项移走已登记的初值。最后一个键移出后释放空树的根节点。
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
            let value = self
                .named
                .remove(key)
                .ok_or_else(|| format!("missing performer counter {owner:?}/{key}"))?;
            state.set(ResourceId::new(id), value);
        }
        if self.named.is_empty() {
            self.named = Named::new();
        }
        self.bound = Some(Box::new(state));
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
        let old = *state.get(id);
        state.set(id, value);
        old
    }

    pub(in crate::engine) fn get(&self, key: &str) -> Option<&f64> {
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
        if let Some(id) = self.resolve(key) {
            self.replace(id, change(self[id]));
        } else {
            let slot = self.named.get_mut(key)?;
            *slot = change(*slot);
        }
        Some(())
    }

    pub(in crate::engine) fn insert(&mut self, key: String, value: f64) {
        if let Some(id) = self.resolve(&key) {
            self.replace(id, value);
        } else {
            self.named.insert(key, value);
        }
    }

    pub(in crate::engine) fn remove(&mut self, key: &str) {
        self.named.remove(key);
    }

    fn project(state: &Counters, out: &mut Named) {
        for (id, &key) in (0..=u8::MAX).zip(state.keys()) {
            out.insert(key.to_owned(), *state.get(ResourceId::new(id)));
        }
    }

    /// 更新观测时复用已有字符串。键集合改变时重建快照。
    pub(super) fn snapshot(&self, out: &mut Named) {
        if out.is_empty() && self.named.is_empty() && self.bound.is_none() {
            return;
        }
        if let Some(state) = &self.bound {
            if out.len() == self.named.len() + state.keys().len()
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
            Self::project(state, out);
        } else if out.len() == self.named.len() && out.keys().eq(self.named.keys()) {
            for (old, current) in out.values_mut().zip(self.named.values()) {
                *old = *current;
            }
        } else {
            out.clone_from(&self.named);
        }
    }

    pub(in crate::engine) fn into_map(mut self) -> Named {
        if let Some(state) = self.bound {
            Self::project(&state, &mut self.named);
        }
        self.named
    }
}
