//! 持久变量在当前实例和它的分支中各自保存。刷新观测时尽量复用已有字符串。
use std::collections::BTreeMap;

type Named = BTreeMap<String, f64>;

#[derive(Clone, Default)]
pub(in crate::engine) struct DynamicValues {
    named: Named,
}
impl From<Named> for DynamicValues {
    fn from(named: Named) -> Self {
        Self { named }
    }
}
impl DynamicValues {
    pub(in crate::engine) fn get(&self, key: &str) -> Option<&f64> {
        self.named.get(key)
    }
    pub(in crate::engine) fn update(
        &mut self,
        key: &str,
        change: impl FnOnce(f64) -> f64,
    ) -> Option<()> {
        let slot = self.named.get_mut(key)?;
        *slot = change(*slot);
        Some(())
    }
    pub(in crate::engine) fn insert(&mut self, key: String, value: f64) {
        self.named.insert(key, value);
    }
    pub(super) fn snapshot(&self, out: &mut Named) {
        if out.len() == self.named.len() && out.keys().eq(self.named.keys()) {
            for (old, current) in out.values_mut().zip(self.named.values()) {
                *old = *current;
            }
        } else {
            out.clone_from(&self.named);
        }
    }
    pub(in crate::engine) fn into_map(self) -> Named {
        self.named
    }
}
