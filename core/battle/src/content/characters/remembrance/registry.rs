//! 按主人保存忆灵的回放配置，建场时核对配置并绑定当前实例。
pub(super) mod aglaea;
use crate::content::prelude::{
    links::{Dispatch, Links, Notice, OnEnter, Query, Registry},
    *,
};
use aglaea::Weaver;
use std::any::Any;

/// 整队建场后按联动种类保存已经绑定的实例。
#[derive(Clone)]
pub(super) struct Remembrance {
    pub(super) weavers: Vec<Weaver>,
}

impl Registry for Remembrance {
    fn fork(&self) -> Box<dyn Registry> {
        Box::new(self.clone())
    }

    fn state(&self) -> &dyn Any {
        self
    }

    fn state_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn query(&self, query: &mut Query<'_>) {
        Weaver::query(&self.weavers, query);
    }

    fn notify(&mut self, notice: Notice<'_>) {
        Weaver::notify(&mut self.weavers, notice);
    }

    fn enter(&mut self, owner: UnitId, actor: UnitId) -> Option<OnEnter> {
        Weaver::enter_sprite(&mut self.weavers, owner, actor)
    }

    fn dispatch(&self) -> Dispatch {
        Weaver::dispatch
    }
}

impl CharacterRules {
    /// 从本次场景恢复忆灵联动。即使配置为空也要核对动作，以识别缺失联动配置的回放。
    pub(crate) fn prepare_links(&self, s: &Scenario) -> Result<Links, String> {
        let weavers = Weaver::prepare(s, self)?;
        Ok(if weavers.is_empty() {
            Links::default()
        } else {
            Links::new(Remembrance { weavers })
        })
    }
}

/// 按主人实例保存组装参数。忆灵在每次入场时绑定当前实例。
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
