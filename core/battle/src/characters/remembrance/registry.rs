//! 忆灵联动注册表。按组保存独立状态，角色从此处接入对应的查询和事件。
mod aglaea;
use super::links::{Battle, Event, Notice, Query};
use crate::model::*;
use aglaea::Weaver;

/// 本场已登记的联动。普通忆灵无需登记。
#[derive(Clone)]
pub(crate) struct Links<'a> {
    weavers: Vec<Weaver<'a>>,
}
impl<'a> Links<'a> {
    pub(crate) fn prepare(scene: &'a Scenario) -> Result<Self, String> {
        Ok(Self {
            weavers: Weaver::prepare(scene)?,
        })
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.weavers.is_empty()
    }
    pub(super) fn query(&self, mut q: Query<'_>) {
        if !self.weavers.is_empty() {
            Weaver::query(&self.weavers, &mut q);
        }
    }
    pub(super) fn notify(&mut self, n: Notice<'_>) {
        if !self.weavers.is_empty() {
            Weaver::notify(&mut self.weavers, n);
        }
    }
    pub(crate) fn enter(b: &mut impl Battle<'a>, owner: usize, actor: usize) {
        Weaver::enter_sprite(b, owner, actor);
    }
    pub(crate) fn dispatch(b: &mut impl Battle<'a>, event: Event<'_>) -> Result<(), String> {
        Weaver::dispatch(b, event)
    }
}
/// 按主人实例保存的组装参数。运行时索引在建场时重新绑定。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum LinkBuild {
    /// 本体没有玩法星级。
    Weaver(AglaeaBuild, Option<u8>),
}
