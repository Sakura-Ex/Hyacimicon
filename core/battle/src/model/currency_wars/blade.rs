//! 前台刃。每个星级共用一份不可变模板，战斗状态由各场景实例维护。
use crate::model::{Scenario, TalentTemplate};
use std::sync::OnceLock;

const SOURCE: &str = include_str!("../../../rules/blade-front.talent");

impl Scenario {
    /// 组装前台「此身未尽」和「倏忽恩赐」。调用方提供开战生命、风属性面板及常规动作。
    pub fn add_blade_front_talents(&mut self, owner: &str, stars: u8) -> Result<(), String> {
        static CACHE: [OnceLock<Result<TalentTemplate, String>>; 3] =
            [const { OnceLock::new() }; 3];
        if !(1..=3).contains(&stars) {
            return Err("Blade requires 1 to 3 stars".into());
        }
        let slot = &CACHE[usize::from(stars - 1)];
        slot.get_or_init(|| TalentTemplate::compile(SOURCE, stars))
            .as_ref()
            .map_err(Clone::clone)?
            .install(self, owner)
    }
}
